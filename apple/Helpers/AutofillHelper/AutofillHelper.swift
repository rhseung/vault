import AppKit
import Palette
import SwiftUI
import VaultKit
import VaultUI

@main
enum AutofillHelper {
    static func main() {
        let app = NSApplication.shared
        app.setActivationPolicy(.accessory)
        MainActor.assumeIsolated {
            Shortcut.shared.install()
            StatusReporter.shared.start()
        }
        app.run()
    }
}

@MainActor
final class Runner {
    private let writer = AccessibilityWriter()
    private lazy var autofill = UniversalAutofill(daemon: DaemonClient(), writer: writer)
    private lazy var palettePanel = PalettePanel { [weak self] choice, context in
        Task { await self?.perform(choice, in: context) }
    }
    private var running = false

    func run() async {
        guard !running else { return }
        running = true
        defer { running = false }
        defer { StatusReporter.shared.report() }
        guard AccessibilityWriter.access != .none else {
            AccessibilityWriter.askForTrust()
            Toast.show("Vault 설정에서 자동완성 권한을 켜세요")
            return
        }
        if let app = NSWorkspace.shared.frontmostApplication, let bundle = app.bundleIdentifier,
            !AccessibilityWriter.isTrusted(for: bundle)
        {
            AccessibilityWriter.askForTrust(for: bundle)
            Toast.show("\(app.localizedName ?? bundle) 자동완성이 허용되지 않음")
            return
        }
        guard let context = writer.read() else {
            NSSound.beep()
            return
        }
        let plan: FillPlan
        do {
            plan = try await autofill.plan(context)
        } catch {
            if DaemonError.needsUnlock(error) {
                palettePanel.show(context: context, plan: nil)
            } else {
                NSSound.beep()
            }
            return
        }
        if plan.direct, let first = plan.candidates.first {
            await write(context, plan: plan, item: first.id, link: false)
        } else {
            palettePanel.show(context: context, plan: plan)
        }
    }

    // 팔레트는 칸을 못 읽어도 연다. 그때는 고른 값을 복사만 한다.
    func palette() {
        let context = AccessibilityWriter.access != .none ? writer.read() : nil
        palettePanel.show(context: context, plan: nil)
    }

    private func perform(_ choice: PaletteChoice, in target: PalettePanel.Target) async {
        switch choice {
        case .fill(let item, let fill, let remember):
            guard let context = target.context else {
                await copy(item: item, fill: fill)
                return
            }
            // 유니버설 자동완성에서 열린 팔레트는 그 계획(채울 칸, 방법 순서)을 그대로 쓴다. 코드나 필드를 따로 고르면 그것만 넣는다.
            let plan = fill == ["fill": .string("login")] ? target.plan ?? FillPlan.manual(fill) : FillPlan.manual(fill)
            // 원래 앱이 다시 앞으로 올라와 입력란이 포커스를 되찾을 때까지 잠깐 기다린다.
            try? await Task.sleep(for: .milliseconds(150))
            await write(context, plan: plan, item: item, link: remember)
        case .copy(let item, let fill):
            await copy(item: item, fill: fill)
        case .show(let item, let fill, let label):
            guard let value = await value(item: item, fill: fill) else { return }
            LargeTypePanel.show(value, label: label)
        }
    }

    private func write(_ context: FocusContext, plan: FillPlan, item: String, link: Bool) async {
        switch await autofill.fill(context, plan: plan, item: item, link: link) {
        case .filled: break
        case .copied: Toast.show("복사됨, ⌘V로 붙여 넣으세요")
        case .failed: NSSound.beep()
        }
    }

    private func copy(item: String, fill: [String: JSONValue]) async {
        guard let value = await value(item: item, fill: fill) else { return }
        Clipboard.shared.copy(value, concealed: true)
        Toast.show("복사됨")
    }

    private func value(item: String, fill: [String: JSONValue]) async -> String? {
        var input = fill
        input["item"] = .string(item)
        let values = try? await DaemonClient().callApproved("autofill.universal-values", input: .object(input), timeout: .seconds(120))
        guard let value = values?["steps"]?.array?.last?["value"]?.string else {
            NSSound.beep()
            return nil
        }
        return value
    }
}

// 키를 받아야 해서 키 창이 될 수 있는 패널이다. 앱을 앞으로 올리지 않고 떠 있다가, 고르면 원래 앱으로 돌아간다.
@MainActor
final class PalettePanel {
    struct Target {
        let context: FocusContext?
        let plan: FillPlan?
    }

    private let panel: KeyPanel
    private let model: PaletteModel
    private var target = Target(context: nil, plan: nil)
    private var previous: NSRunningApplication?

    init(choose: @escaping @MainActor (PaletteChoice, Target) -> Void) {
        panel = KeyPanel(
            contentRect: NSRect(x: 0, y: 0, width: PaletteView.width, height: 420),
            styleMask: [.nonactivatingPanel, .borderless],
            backing: .buffered,
            defer: false
        )
        var forward: (@MainActor (PaletteChoice) -> Void)?
        var settled: (@MainActor (Bool) -> Void)?
        model = PaletteModel(
            daemon: DaemonClient(),
            openApp: Self.openVault,
            settled: { settled?($0) },
            choose: { forward?($0) }
        )
        panel.level = .floating
        panel.isOpaque = false
        panel.backgroundColor = .clear
        panel.hasShadow = true
        panel.hidesOnDeactivate = false
        panel.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary]
        forward = { [weak self] choice in
            guard let self else { return }
            let target = self.target
            self.hide()
            choose(choice, target)
        }
        settled = { [weak self] in self?.unlockSettled(opened: $0) }
        let root = PaletteView(model: model) { [weak self] in self?.hide() }
            .frame(width: PaletteView.width)
            .fixedSize()
        panel.contentView = NSHostingView(rootView: root)
        // Touch ID 창이 키 입력을 가져가는 동안에는 닫지 않는다.
        panel.onResignKey = { [weak self] in
            guard let self, self.model.gate != .unlocking else { return }
            self.hide()
        }
    }

    // 헬퍼는 Vault.app/Contents/Library/LoginItems 안에 있다. Touch ID는 맥 앱만 물을 수 있어 꺼져 있으면 켠다.
    private static func openVault() {
        guard NSRunningApplication.runningApplications(withBundleIdentifier: "me.rhseung.vault").isEmpty else { return }
        let app = (0..<4).reduce(Bundle.main.bundleURL) { url, _ in url.deletingLastPathComponent() }
        let configuration = NSWorkspace.OpenConfiguration()
        configuration.activates = false
        NSWorkspace.shared.openApplication(at: app, configuration: configuration)
    }

    func show(context: FocusContext?, plan: FillPlan?) {
        target = Target(context: context, plan: plan)
        previous = NSWorkspace.shared.frontmostApplication
        if let plan {
            model.present(candidates: plan.candidates)
        } else {
            model.reset()
        }
        let screen = NSScreen.main?.visibleFrame ?? .zero
        panel.setFrameTopLeftPoint(NSPoint(x: screen.midX - PaletteView.width / 2, y: screen.maxY - screen.height * 0.22))
        panel.makeKeyAndOrderFront(nil)
        NSApp.activate()
    }

    // Touch ID를 기다리는 동안 다른 앱으로 옮겼으면 거기서 치던 글자를 빼앗지 않는다.
    private func unlockSettled(opened: Bool) {
        guard panel.isVisible else { return }
        let front = NSWorkspace.shared.frontmostApplication
        let own = [Bundle.main.bundleIdentifier, "me.rhseung.vault"]
        let stayed = front == nil || front == previous || own.contains(front?.bundleIdentifier)
        if opened, stayed {
            panel.makeKeyAndOrderFront(nil)
            NSApp.activate()
        } else {
            hide(returning: stayed)
        }
    }

    private func hide(returning: Bool = true) {
        guard panel.isVisible else { return }
        model.cancelUnlock()
        panel.orderOut(nil)
        if returning { previous?.activate() }
    }
}

final class KeyPanel: NSPanel {
    var onResignKey: (() -> Void)?

    override var canBecomeKey: Bool { true }

    override func resignKey() {
        super.resignKey()
        onResignKey?()
    }
}

// 가상 키패드처럼 붙여 넣을 수 없는 칸을 위해 값을 크게 띄워 보고 누르게 한다.
@MainActor
enum LargeTypePanel {
    private static var panel: KeyPanel?

    static func show(_ value: String, label: String) {
        let view = VStack(alignment: .leading, spacing: 12) {
            Text(label)
                .font(.system(size: 13, weight: .semibold))
                .foregroundStyle(.secondary)
            LargeType(value)
        }
        .padding(24)
        .background(.regularMaterial, in: RoundedRectangle(cornerRadius: Tokens.Radius.window, style: .continuous))
        .fixedSize()
        let hosting = NSHostingView(rootView: view)
        let next = KeyPanel(
            contentRect: NSRect(origin: .zero, size: hosting.fittingSize),
            styleMask: [.nonactivatingPanel, .borderless],
            backing: .buffered,
            defer: false
        )
        next.level = .floating
        next.isOpaque = false
        next.backgroundColor = .clear
        next.hasShadow = true
        next.contentView = hosting
        next.center()
        next.onResignKey = { [weak next] in next?.orderOut(nil) }
        panel?.orderOut(nil)
        panel = next
        next.makeKeyAndOrderFront(nil)
        NSApp.activate()
    }
}

@MainActor
enum Toast {
    static func show(_ text: String) {
        let label = NSTextField(labelWithString: text)
        label.font = .systemFont(ofSize: 13, weight: .medium)
        label.sizeToFit()
        let size = NSSize(width: label.frame.width + 32, height: 36)
        let panel = NSPanel(
            contentRect: NSRect(origin: .zero, size: size),
            styleMask: [.nonactivatingPanel, .borderless],
            backing: .buffered,
            defer: false
        )
        panel.level = .statusBar
        panel.isOpaque = false
        panel.backgroundColor = .clear
        panel.hasShadow = true
        let background = NSVisualEffectView(frame: NSRect(origin: .zero, size: size))
        background.material = .hudWindow
        background.state = .active
        background.wantsLayer = true
        background.layer?.cornerRadius = size.height / 2
        label.frame.origin = NSPoint(x: 16, y: (size.height - label.frame.height) / 2)
        background.addSubview(label)
        panel.contentView = background
        let mouse = NSEvent.mouseLocation
        panel.setFrameOrigin(NSPoint(x: mouse.x - size.width / 2, y: mouse.y + 24))
        panel.orderFrontRegardless()
        Task {
            try? await Task.sleep(for: .seconds(2))
            panel.orderOut(nil)
        }
    }
}

// 맥 앱의 자동완성 설정 화면이 헬퍼의 권한을 데몬을 거쳐 본다. 앱이 부탁하면 권한을 묻거나 다시 등록한다.
@MainActor
final class StatusReporter {
    static let shared = StatusReporter()
    private let daemon = DaemonClient()

    func start() {
        let center = DistributedNotificationCenter.default()
        for request in HelperRequest.allCases {
            center.addObserver(forName: request.name, object: nil, queue: .main) { _ in
                MainActor.assumeIsolated { StatusReporter.shared.handle(request) }
            }
        }
        report()
    }

    func handle(_ request: HelperRequest) {
        switch request {
        case .askAccessibility:
            AccessibilityWriter.askForTrust()
        case .resetAccessibility:
            resetAccessibility()
        case .askTerminal:
            for bundle in TerminalInput.bundles {
                _ = TerminalInput(bundle: bundle)?.permission(ask: true)
            }
        case .report:
            break
        case .shortcuts:
            Shortcut.shared.register()
        }
        report()
    }

    func report() {
        _ = try? daemon.call("daemon.helper.report", input: HelperStatus.current(shortcutProblems: Shortcut.shared.problems).json)
    }

    // 서명이 바뀐 헬퍼는 목록에 켜져 있어도 거부된다. 우리 항목만 지우고 다시 묻는다.
    private func resetAccessibility() {
        guard let bundle = Bundle.main.bundleIdentifier else { return }
        // 앱을 골라 허용한 기록은 macOS 27.3부터 따로 있다. 그 전 판은 이 이름을 몰라 오류로 끝나고 만다.
        for service in ["Accessibility", "AccessibilityPerTarget"] {
            let reset = Process()
            reset.executableURL = URL(fileURLWithPath: "/usr/bin/tccutil")
            reset.arguments = ["reset", service, bundle]
            guard (try? reset.run()) != nil else { continue }
            reset.waitUntilExit()
        }
        AccessibilityWriter.askForTrust()
    }
}
