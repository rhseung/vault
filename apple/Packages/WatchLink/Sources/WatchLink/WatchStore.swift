import Foundation
import Security

// 워치 앱과 컴플리케이션이 같이 읽는다.
// 기기 밖으로 나가지 않고(ThisDeviceOnly), 재시동 뒤 처음 잠금을 풀기 전에는 읽을 수 없다.
public struct WatchStore: Sendable {
    public static let service = "me.rhseung.vault.watch"

    public init() {}

    private var query: [String: Any] {
        [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: Self.service,
            kSecAttrAccount as String: "payload",
            kSecUseDataProtectionKeychain as String: kCFBooleanTrue as Any,
        ]
    }

    public func save(_ payload: WatchPayload) throws {
        SecItemDelete(query as CFDictionary)
        guard !payload.isEmpty else { return }
        var attributes = query
        attributes[kSecValueData as String] = try payload.encoded()
        attributes[kSecAttrAccessible as String] = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
        let status = SecItemAdd(attributes as CFDictionary, nil)
        guard status == errSecSuccess else { throw WatchStoreError.status(status) }
    }

    public func load() -> WatchPayload {
        var request = query
        request[kSecReturnData as String] = kCFBooleanTrue
        request[kSecMatchLimit as String] = kSecMatchLimitOne
        var result: CFTypeRef?
        guard SecItemCopyMatching(request as CFDictionary, &result) == errSecSuccess, let data = result as? Data else {
            return .empty
        }
        return (try? WatchPayload.decode(data)) ?? .empty
    }
}

public enum WatchStoreError: Error, Equatable {
    case status(OSStatus)
}
