import AppKit
import Carbon.HIToolbox
import VaultKit

// 기본 단축키 ⌘\. Carbon 단축키는 이벤트를 삼켜 맨 앞 앱에 \가 들어가지 않는다.
@MainActor
final class Shortcut {
    static let shared = Shortcut()
    private(set) var problems: [HelperShortcut.Name: ShortcutProblem] = [:]
    private var registrations: [ShortcutRegistration] = []
    nonisolated private static let paletteID: UInt32 = 2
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
                let palette = id.id == Shortcut.paletteID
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
        for registration in registrations { registration.remove() }
        registrations = []
        problems = [:]
        let result = Result { try DaemonClient().call("daemon.shortcuts") }
        if case .failure = result, attempt < 30 {
            Task { @MainActor in
                try? await Task.sleep(for: .seconds(2))
                self.register(attempt: attempt + 1)
                StatusReporter.shared.report()
            }
        }
        let saved = try? result.get()
        for (name, id) in [(HelperShortcut.Name.fill, UInt32(1)), (.palette, Self.paletteID)] {
            guard let shortcut = HelperShortcut.read(saved, name) else { continue }
            let registration = ShortcutRegistration(shortcut, id: id)
            registrations.append(registration)
            problems[name] = registration.problem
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
