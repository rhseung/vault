#if os(macOS)
import Foundation
import Security

// vaultd가 grant 받은 값만 따로 암호화해 두는 키. Vault가 잠겨도 에이전트가 grant 안의 값을 쓰게 하려는 것이라
// 생체 조건 없이 "맥이 로그인돼 풀려 있을 때"만 걸고 Secure Enclave 키로 감싼다(developer-secrets.md 5.4).
public struct GrantKeyStore: Sendable {
    static let service = "me.rhseung.vault.grant"
    static let tag = Data("me.rhseung.vault.grant-key".utf8)
    static let algorithm = SecKeyAlgorithm.eciesEncryptionCofactorVariableIVX963SHA256AESGCM

    public init() {}

    private var sealedQuery: [String: Any] {
        [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: Self.service,
            kSecAttrAccount as String: "key",
            kSecUseDataProtectionKeychain as String: kCFBooleanTrue as Any,
        ]
    }

    private var keyQuery: [String: Any] {
        [
            kSecClass as String: kSecClassKey,
            kSecAttrApplicationTag as String: Self.tag,
            kSecAttrKeyType as String: kSecAttrKeyTypeECSECPrimeRandom,
            kSecUseDataProtectionKeychain as String: kCFBooleanTrue as Any,
        ]
    }

    public func load() throws -> Data {
        if let key = try? open() { return key }
        return try create()
    }

    private func open() throws -> Data {
        var request = keyQuery
        request[kSecReturnRef as String] = kCFBooleanTrue
        var item: CFTypeRef?
        try status(SecItemCopyMatching(request as CFDictionary, &item))
        guard let item, CFGetTypeID(item) == SecKeyGetTypeID() else { throw KeychainError.missing }
        // swiftlint:disable:next force_cast
        let enclave = item as! SecKey
        var sealedRequest = sealedQuery
        sealedRequest[kSecReturnData as String] = kCFBooleanTrue
        var sealed: CFTypeRef?
        try status(SecItemCopyMatching(sealedRequest as CFDictionary, &sealed))
        guard let sealed = sealed as? Data else { throw KeychainError.missing }
        var error: Unmanaged<CFError>?
        guard let key = SecKeyCreateDecryptedData(enclave, Self.algorithm, sealed as CFData, &error) as Data?, key.count == 32 else {
            throw KeychainError.crypto
        }
        return key
    }

    private func create() throws -> Data {
        for query in [sealedQuery, keyQuery] {
            let deleted = SecItemDelete(query as CFDictionary)
            if deleted != errSecItemNotFound { try status(deleted) }
        }
        var bytes = [UInt8](repeating: 0, count: 32)
        try status(SecRandomCopyBytes(kSecRandomDefault, bytes.count, &bytes))
        let key = Data(bytes)
        let enclave = try makeEnclaveKey()
        guard let publicKey = SecKeyCopyPublicKey(enclave) else { throw KeychainError.crypto }
        var error: Unmanaged<CFError>?
        guard let sealed = SecKeyCreateEncryptedData(publicKey, Self.algorithm, key as CFData, &error) as Data? else {
            throw KeychainError.crypto
        }
        var attributes = sealedQuery
        attributes[kSecValueData as String] = sealed
        attributes[kSecAttrAccessible as String] = kSecAttrAccessibleWhenUnlockedThisDeviceOnly
        try status(SecItemAdd(attributes as CFDictionary, nil))
        return key
    }

    private func makeEnclaveKey() throws -> SecKey {
        var error: Unmanaged<CFError>?
        guard
            let access = SecAccessControlCreateWithFlags(nil, kSecAttrAccessibleWhenUnlockedThisDeviceOnly, [.privateKeyUsage], &error)
        else { throw KeychainError.crypto }
        let attributes: [String: Any] = [
            kSecAttrKeyType as String: kSecAttrKeyTypeECSECPrimeRandom,
            kSecAttrKeySizeInBits as String: 256,
            kSecAttrTokenID as String: kSecAttrTokenIDSecureEnclave,
            kSecUseDataProtectionKeychain as String: kCFBooleanTrue as Any,
            kSecPrivateKeyAttrs as String: [
                kSecAttrIsPermanent as String: kCFBooleanTrue as Any,
                kSecAttrApplicationTag as String: Self.tag,
                kSecAttrAccessControl as String: access,
            ] as [String: Any],
        ]
        guard let key = SecKeyCreateRandomKey(attributes as CFDictionary, &error) else { throw KeychainError.crypto }
        return key
    }

    private func status(_ code: OSStatus) throws {
        guard code == errSecSuccess else { throw KeychainError.status(code) }
    }
}
#endif
