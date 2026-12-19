import AppKit
import Carbon.HIToolbox
import VaultKit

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
    private let runner = Runner()

    func install() {
        var spec = EventTypeSpec(eventClass: OSType(kEventClassKeyboard), eventKind: UInt32(kEventHotKeyPressed))
        InstallEventHandler(
            GetApplicationEventTarget(),
            { _, _, _ in
                DispatchQueue.main.async {
                    MainActor.assumeIsolated { Shortcut.shared.pressed() }
                }
                return noErr
            },
            1,
            &spec,
            nil,
            nil
        )
        let id = EventHotKeyID(signature: OSType(0x5641_4C54), id: 1)
        RegisterEventHotKey(UInt32(kVK_ANSI_Backslash), UInt32(cmdKey), id, GetApplicationEventTarget(), 0, &hotKey)
    }

    func pressed() {
        Task { await runner.run() }
    }
}

@MainActor
final class Runner {
    private let writer = AccessibilityWriter()
    private lazy var autofill = UniversalAutofill(daemon: DaemonClient(), writer: writer)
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
        let choice: (item: String, link: Bool)?
        if plan.direct, let first = plan.candidates.first {
            choice = (first.id, false)
        } else {
            choice = CandidateMenu.choose(plan.candidates, offerLink: plan.askToLink)
        }
        guard let choice else { return }
        let outcome = await autofill.fill(context, plan: plan, item: choice.item, link: choice.link)
        switch outcome {
        case .filled: break
        case .copied: Toast.show("복사됨, ⌘V로 붙여 넣으세요")
        case .failed: NSSound.beep()
        }
    }
}

// 고르는 목록은 팔레트가 생기기 전까지 마우스 위치의 메뉴로 띄운다. ⌥를 누르면 고른 항목을 이 앱에 기억한다.
@MainActor
enum CandidateMenu {
    static func choose(_ candidates: [FillCandidate], offerLink: Bool) -> (item: String, link: Bool)? {
        guard !candidates.isEmpty else {
            NSSound.beep()
            return nil
        }
        let menu = NSMenu()
        let target = MenuTarget()
        for candidate in candidates {
            let title = candidate.subtitle.isEmpty ? candidate.title : "\(candidate.title)  \(candidate.subtitle)"
            menu.addItem(target.item(title, id: candidate.id, link: false))
            if offerLink {
                let remember = target.item("\(title)  이 앱에 기억", id: candidate.id, link: true)
                remember.keyEquivalentModifierMask = .option
                remember.isAlternate = true
                menu.addItem(remember)
            }
        }
        NSApp.activate()
        _ = menu.popUp(positioning: nil, at: NSEvent.mouseLocation, in: nil)
        return target.chosen
    }
}

@MainActor
final class MenuTarget: NSObject {
    var chosen: (item: String, link: Bool)?

    func item(_ title: String, id: String, link: Bool) -> NSMenuItem {
        let item = NSMenuItem(title: title, action: #selector(pick(_:)), keyEquivalent: "")
        item.target = self
        item.representedObject = [id, link ? "link" : ""]
        return item
    }

    @objc func pick(_ sender: NSMenuItem) {
        guard let values = sender.representedObject as? [String], let id = values.first else { return }
        chosen = (id, values.last == "link")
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
