import Foundation
import Security
import VaultCore

public struct WidgetCode: Codable, Equatable, Sendable, Identifiable {
    public let id: String
    public let title: String
    public let uri: String

    public init(id: String, title: String, uri: String) {
        self.id = id
        self.title = title
        self.uri = uri
    }

    public func code(at date: Date) -> WidgetCodeNow? {
        guard let now = try? totpCode(uri: uri, unixSeconds: UInt64(max(0, date.timeIntervalSince1970))) else { return nil }
        return WidgetCodeNow(code: now.code, remaining: Int(now.remaining), period: Int(now.period))
    }
}

public struct WidgetCodeNow: Sendable {
    public let code: String
    public let remaining: Int
    public let period: Int
}

#if os(iOS)
// 위젯은 금고를 열 수 없어서, 사용자가 설정에서 켠 경우에만 즐겨찾기 2FA의 otpauth 링크를 이 기기 키체인에 따로 둔다.
// 기기 밖으로 나가지 않고(ThisDeviceOnly), 재시동 뒤 처음 잠금을 풀기 전에는 읽을 수 없다.
public struct WidgetCodeStore: Sendable {
    public static let service = "me.rhseung.vault.widget"

    public init() {}

    private var query: [String: Any] {
        [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: Self.service,
            kSecAttrAccount as String: "codes",
            kSecUseDataProtectionKeychain as String: kCFBooleanTrue as Any,
        ]
    }

    public func save(_ codes: [WidgetCode]) throws {
        SecItemDelete(query as CFDictionary)
        guard !codes.isEmpty else { return }
        var attributes = query
        attributes[kSecValueData as String] = try JSONEncoder().encode(codes)
        attributes[kSecAttrAccessible as String] = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
        let status = SecItemAdd(attributes as CFDictionary, nil)
        guard status == errSecSuccess else { throw KeychainError.status(status) }
    }

    public func load() -> [WidgetCode] {
        var request = query
        request[kSecReturnData as String] = kCFBooleanTrue
        request[kSecMatchLimit as String] = kSecMatchLimitOne
        var result: CFTypeRef?
        guard SecItemCopyMatching(request as CFDictionary, &result) == errSecSuccess, let data = result as? Data else { return [] }
        return (try? JSONDecoder().decode([WidgetCode].self, from: data)) ?? []
    }

    public func clear() {
        SecItemDelete(query as CFDictionary)
    }
}
#endif
