#if os(macOS)
import Carbon.HIToolbox

// 전역 단축키 하나를 건다. 1Password처럼 독점으로 건 앱이 있어도 일반 등록은 성공으로 답하고 누른 키만 오지 않는다.
@MainActor
public final class ShortcutRegistration {
    private static let signature = OSType(0x5641_4C54)

    public let problem: ShortcutProblem?
    private let reference: EventHotKeyRef?

    public init(_ shortcut: HelperShortcut, id: UInt32) {
        let id = EventHotKeyID(signature: Self.signature, id: id)
        let target = GetApplicationEventTarget()
        // 독점으로 걸어 봐야 거절된다. 독점은 다른 앱의 단축키를 막으므로 확인만 하고 푼다.
        // 다른 앱이 일반으로 건 조합은 이렇게도 알 수 없어, 문제가 없다고 단정하지는 못한다.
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
        let exists = OSStatus(eventHotKeyExistsErr)
        if probed == exists || status == exists || Self.systemUses(shortcut) {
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
