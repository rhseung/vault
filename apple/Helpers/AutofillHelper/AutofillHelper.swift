import AppKit
import Carbon.HIToolbox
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

// 기본 단축키 ⌘\. Carbon 단축키는 이벤트를 삼켜 맨 앞 앱에 \가 들어가지 않는다.
@MainActor
final class Shortcut {
    static let shared = Shortcut()
    private var hotKey: EventHotKeyRef?
    private var paletteKey: EventHotKeyRef?
    private let runner = Runner()

    func install() {
        var spec = EventTypeSpec(eventClass: OSType(kEventClassKeyboard), eventKind: UInt32(kEventHotKeyPressed))
        InstallEventHandler(
            GetApplicationEventTarget(),
            { _, event, _ in
                var id = EventHotKeyID()
                GetEventParameter(
                    event,
                    EventParamName(kEventParamDirectObject),
                    EventParamType(typeEventHotKeyID),
                    nil,
                    MemoryLayout<EventHotKeyID>.size,
                    nil,
                    &id
                )
                let palette = id.id == 2
                DispatchQueue.main.async {
                    MainActor.assumeIsolated { Shortcut.shared.pressed(palette: palette) }
                }
                return noErr
            },
            1,
            &spec,
            nil,
            nil
        )
        register()
    }

    // 맥 앱이 설정에서 바꾼 단축키는 데몬에 있다. 데몬이 아직 뜨지 않았으면 기본값으로 걸어 두고,
    // 데몬이 답할 때까지 다시 읽어 사용자가 고른 단축키로 바꾼다.
    func register(attempt: Int = 0) {
        if let hotKey { UnregisterEventHotKey(hotKey) }
        if let paletteKey { UnregisterEventHotKey(paletteKey) }
        hotKey = nil
        paletteKey = nil
        let result = Result { try DaemonClient().call("daemon.shortcuts") }
        if case .failure = result, attempt < 30 {
            Task { @MainActor in
                try? await Task.sleep(for: .seconds(2))
                self.register(attempt: attempt + 1)
            }
        }
        let saved = try? result.get()
        if let fill = HelperShortcut.read(saved, .fill) {
            let id = EventHotKeyID(signature: OSType(0x5641_4C54), id: 1)
            RegisterEventHotKey(fill.key, fill.modifiers, id, GetApplicationEventTarget(), 0, &hotKey)
        }
        if let palette = HelperShortcut.read(saved, .palette) {
            let id = EventHotKeyID(signature: OSType(0x5641_4C54), id: 2)
            RegisterEventHotKey(palette.key, palette.modifiers, id, GetApplicationEventTarget(), 0, &paletteKey)
        }
    }

    func pressed(palette: Bool) {
        if palette {
            runner.palette()
        } else {
            Task { await runner.run() }
        }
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
        guard AccessibilityWriter.isTrusted else {
            AccessibilityWriter.askForTrust()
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
            NSSound.beep()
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
        let context = AccessibilityWriter.isTrusted ? writer.read() : nil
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
        model = PaletteModel(daemon: DaemonClient()) { forward?($0) }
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
        let root = PaletteView(model: model) { [weak self] in self?.hide() }
            .frame(width: PaletteView.width)
            .fixedSize()
        panel.contentView = NSHostingView(rootView: root)
        panel.onResignKey = { [weak self] in self?.hide() }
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

    private func hide() {
        guard panel.isVisible else { return }
        panel.orderOut(nil)
        previous?.activate()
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
        _ = try? daemon.call("daemon.helper.report", input: HelperStatus.current().json)
    }

    // 서명이 바뀐 헬퍼는 목록에 켜져 있어도 거부된다. 우리 항목만 지우고 다시 묻는다.
    private func resetAccessibility() {
        guard let bundle = Bundle.main.bundleIdentifier else { return }
        let reset = Process()
        reset.executableURL = URL(fileURLWithPath: "/usr/bin/tccutil")
        reset.arguments = ["reset", "Accessibility", bundle]
        try? reset.run()
        reset.waitUntilExit()
        AccessibilityWriter.askForTrust()
    }
}
