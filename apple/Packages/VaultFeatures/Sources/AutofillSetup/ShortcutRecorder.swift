#if os(macOS)
import AppKit
import SwiftUI
import VaultKit
import VaultUI

// 누르면 다음 키 조합을 받는다. Esc는 그만두기, Delete는 단축키 끄기.
struct ShortcutRecorder: View {
    let change: (HelperShortcut?) -> Void
    @State private var recording = false
    @State private var monitor: Any?

    var body: some View {
        Button(recording ? "키 입력" : "바꾸기") {
            recording ? stop() : start()
        }
        .buttonStyle(.capsule(recording ? .primary : .secondary))
        .onDisappear(perform: stop)
    }

    private func start() {
        recording = true
        monitor = NSEvent.addLocalMonitorForEvents(matching: .keyDown) { event in
            handle(event)
            return nil
        }
    }

    private func stop() {
        recording = false
        if let monitor { NSEvent.removeMonitor(monitor) }
        monitor = nil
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
#endif
