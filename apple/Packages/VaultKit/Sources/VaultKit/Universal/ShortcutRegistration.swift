#if os(macOS)
import Carbon.HIToolbox

// 전역 단축키 하나를 건다. 다른 앱이 먼저 건 조합도 오류 없이 걸리지만 누른 키는 오지 않을 수 있어, 겹치는지를 따로 알아낸다.
@MainActor
public final class ShortcutRegistration {
    private static let signature = OSType(0x5641_4C54)

    public let problem: ShortcutProblem?
    private let reference: EventHotKeyRef?

    public init(_ shortcut: HelperShortcut, id: UInt32) {
        let id = EventHotKeyID(signature: Self.signature, id: id)
        let target = GetApplicationEventTarget()
        // 독점으로 걸어 보면 이미 걸린 조합은 거절된다. 독점은 다른 앱의 단축키를 막으므로 확인만 하고 푼다.
        var probe: EventHotKeyRef?
        let probed = RegisterEventHotKey(
            shortcut.key,
            shortcut.modifiers,
            id,
            target,
            OptionBits(kEventHotKeyExclusive),
            &probe
        )
        if let probe { UnregisterEventHotKey(probe) }
        var made: EventHotKeyRef?
        let status = RegisterEventHotKey(shortcut.key, shortcut.modifiers, id, target, 0, &made)
        reference = made
        if probed == OSStatus(eventHotKeyExistsErr) || Self.systemUses(shortcut) {
            problem = .taken
        } else {
            problem = status == noErr ? nil : .failed
        }
    }

    public func remove() {
        if let reference { UnregisterEventHotKey(reference) }
    }

    // 시스템 단축키와 겹치는 조합은 Carbon이 성공으로 답한다.
    private static func systemUses(_ shortcut: HelperShortcut) -> Bool {
        var list: Unmanaged<CFArray>?
        guard CopySymbolicHotKeys(&list) == noErr, let keys = list?.takeRetainedValue() as? [[String: Any]] else { return false }
        return keys.contains { key in
            key[kHISymbolicHotKeyEnabled] as? Bool == true
                && key[kHISymbolicHotKeyCode] as? Int == Int(shortcut.key)
                && key[kHISymbolicHotKeyModifiers] as? Int == Int(shortcut.modifiers)
        }
    }
}
#endif
