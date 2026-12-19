#if !os(watchOS)
import Foundation
import Security
import VaultCore

// 원격 승인에 서명하는 이 기기의 Ed25519 키. 기기 밖으로 옮기지 않고(ThisDeviceOnly), 공개키만 기기 목록에 올린다.
// 승인 화면은 금고를 연 뒤에만 뜨므로 키 자체에는 생체 인증을 걸지 않는다.
public struct DeviceSigningKeyStore: Sendable {
    public static let service = "me.rhseung.vault.signing"

    public init() {}

    private var query: [String: Any] {
        [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: Self.service,
            kSecAttrAccount as String: "device",
            kSecUseDataProtectionKeychain as String: kCFBooleanTrue as Any,
        ]
    }

    public func secret() throws -> Data {
        try stored().prefix(32)
    }

    public func publicKey() throws -> Data {
        try stored().suffix(32)
    }

    // 비밀 32바이트 뒤에 공개 32바이트를 붙여 한 항목에 둔다. 없으면 만든다.
    private func stored() throws -> Data {
        var request = query
        request[kSecReturnData as String] = kCFBooleanTrue
        request[kSecMatchLimit as String] = kSecMatchLimitOne
        var result: CFTypeRef?
        let status = SecItemCopyMatching(request as CFDictionary, &result)
        if status == errSecSuccess, let data = result as? Data, data.count == 64 { return data }
        guard status == errSecItemNotFound else { throw KeychainError.status(status) }
        let key = try newDeviceSigningKey()
        let data = key.secret + key.`public`
        var attributes = query
        attributes[kSecValueData as String] = data
        attributes[kSecAttrAccessible as String] = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
        let added = SecItemAdd(attributes as CFDictionary, nil)
        guard added == errSecSuccess else { throw KeychainError.status(added) }
        return data
    }
}
#endif
