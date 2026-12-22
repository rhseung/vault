#if os(macOS)
import AppKit
import SwiftUI
import VaultKit
import VaultUI

// 누르면 다음 키 조합을 받는다. Esc는 그만두기, Delete는 단축키 끄기.
// 키는 기록을 시작한 창에서만 받고, 그 창이 키 창을 잃거나 다른 행이 기록을 시작하면 그만둔다.
struct ShortcutRecorder: View {
    let change: (HelperShortcut?) -> Void
    @State private var recording = false
    @State private var monitor: Any?
    @State private var observers: [NSObjectProtocol] = []
    @State private var token = UUID()

    var body: some View {
        Button(recording ? "키 입력" : "바꾸기") {
            recording ? stop() : start()
        }
        .buttonStyle(.capsule(recording ? .primary : .secondary))
        .onDisappear(perform: stop)
    }

    private func start() {
        guard let window = NSApp.keyWindow else { return }
        NotificationCenter.default.post(name: .shortcutRecordingStarted, object: token)
        recording = true
        monitor = NSEvent.addLocalMonitorForEvents(matching: .keyDown) { event in
            guard event.window === window else { return event }
            handle(event)
            return nil
        }
        let center = NotificationCenter.default
        let mine = token
        observers = [
            center.addObserver(forName: NSWindow.didResignKeyNotification, object: window, queue: .main) { _ in
                MainActor.assumeIsolated { stop() }
            },
            center.addObserver(forName: .shortcutRecordingStarted, object: nil, queue: .main) { note in
                guard (note.object as? UUID) != mine else { return }
                MainActor.assumeIsolated { stop() }
            },
        ]
    }

    private func stop() {
        recording = false
        if let monitor { NSEvent.removeMonitor(monitor) }
        monitor = nil
        for observer in observers { NotificationCenter.default.removeObserver(observer) }
        observers = []
    }

    private func handle(_ event: NSEvent) {
        switch event.keyCode {
        case 53:
            stop()
        case 51, 117:
            stop()
            change(nil)
        default:
            let made = HelperShortcut(
                key: UInt32(event.keyCode),
                modifiers: Self.carbon(event.modifierFlags),
                label: event.charactersIgnoringModifiers ?? ""
            )
            guard made.usable else {
                NSSound.beep()
                return
            }
            stop()
            change(made)
        }
    }

    static func carbon(_ flags: NSEvent.ModifierFlags) -> UInt32 {
        var value: UInt32 = 0
        if flags.contains(.command) { value |= HelperShortcut.command }
        if flags.contains(.shift) { value |= HelperShortcut.shift }
        if flags.contains(.option) { value |= HelperShortcut.option }
        if flags.contains(.control) { value |= HelperShortcut.control }
        return value
    }
}

extension Notification.Name {
    fileprivate static let shortcutRecordingStarted = Notification.Name("vault.shortcutRecordingStarted")
}
#endif
