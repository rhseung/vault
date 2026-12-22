#if !os(watchOS)
import Foundation
import LocalAuthentication
import Security

public enum KeychainError: Error, Equatable {
    case status(OSStatus)
    case missing
    case crypto
    case cancelled
}

// 루트 키는 iCloud 키체인으로 기기 사이를 옮긴다. 동기화 항목에는 생체 인증 접근 제어를 걸 수 없어서
// AfterFirstUnlock으로 두고, 앱은 처음 한 번만 읽어 Secure Enclave로 감싼 기기 사본을 만든다(architecture.md 3.4).
public struct RootKeyStore: Sendable {
    public static let service = "me.rhseung.vault.root"
    private let account: String

    public init(account: String = "root") {
        self.account = account
    }

    var query: [String: Any] {
        [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: Self.service,
            kSecAttrAccount as String: account,
            kSecAttrSynchronizable as String: kCFBooleanTrue as Any,
            kSecUseDataProtectionKeychain as String: kCFBooleanTrue as Any,
        ]
    }

    public func save(_ key: Data) throws {
        SecItemDelete(query as CFDictionary)
        var attributes = query
        attributes[kSecValueData as String] = key
        attributes[kSecAttrAccessible as String] = kSecAttrAccessibleAfterFirstUnlock
        try check(SecItemAdd(attributes as CFDictionary, nil))
    }

    public func load() throws -> Data? {
        var request = query
        request[kSecReturnData as String] = kCFBooleanTrue
        request[kSecMatchLimit as String] = kSecMatchLimitOne
        var result: CFTypeRef?
        let status = SecItemCopyMatching(request as CFDictionary, &result)
        if status == errSecItemNotFound { return nil }
        try check(status)
        return result as? Data
    }

    public func delete() throws {
        let status = SecItemDelete(query as CFDictionary)
        if status != errSecItemNotFound { try check(status) }
    }
}

// 사본을 여는 방법. 기기 암호는 늘 마지막 수단으로 남긴다.
public struct UnlockMethods: OptionSet, Sendable {
    public let rawValue: Int
    public init(rawValue: Int) { self.rawValue = rawValue }

    public static let biometry = UnlockMethods(rawValue: 1)
    public static let watch = UnlockMethods(rawValue: 2)
    public static let all: UnlockMethods = [.biometry, .watch]

    static let key = "unlockMethods"

    public static func load(appGroup: String) -> UnlockMethods {
        let defaults = UserDefaults(suiteName: appGroup)
        guard let raw = defaults?.object(forKey: key) as? Int else { return .all }
        return UnlockMethods(rawValue: raw)
    }

    public func save(appGroup: String) {
        UserDefaults(suiteName: appGroup)?.set(rawValue, forKey: Self.key)
    }

    var flags: SecAccessControlCreateFlags {
        var flags: SecAccessControlCreateFlags = [.privateKeyUsage, .or, .devicePasscode]
        if contains(.biometry) { flags.insert(.biometryCurrentSet) }
        #if os(macOS)
        if contains(.watch) { flags.insert(.companion) }
        #endif
        return flags
    }
}

// 금고 키 묶음을 이 기기의 Secure Enclave P-256 키로 감싼 사본. 열 때마다 Face ID, Touch ID(또는 기기 암호)를 거친다.
public struct DeviceKeyCache: Sendable {
    public static let service = "me.rhseung.vault.cache"
    static let tag = Data("me.rhseung.vault.device-key".utf8)
    static let algorithm = SecKeyAlgorithm.eciesEncryptionCofactorVariableIVX963SHA256AESGCM

    private let allowPasscode: Bool
    private let methods: UnlockMethods?

    public init(allowPasscode: Bool = false) {
        self.allowPasscode = allowPasscode
        methods = nil
    }

    public init(methods: UnlockMethods) {
        allowPasscode = true
        self.methods = methods
    }

    var sealedQuery: [String: Any] {
        [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: Self.service,
            kSecAttrAccount as String: "bundle",
            kSecUseDataProtectionKeychain as String: kCFBooleanTrue as Any,
        ]
    }

    var keyQuery: [String: Any] {
        [
            kSecClass as String: kSecClassKey,
            kSecAttrApplicationTag as String: Self.tag,
            kSecAttrKeyType as String: kSecAttrKeyTypeECSECPrimeRandom,
            kSecUseDataProtectionKeychain as String: kCFBooleanTrue as Any,
        ]
    }

    var accessFlags: SecAccessControlCreateFlags {
        if let methods { return methods.flags }
        return allowPasscode ? [.privateKeyUsage, .userPresence] : [.privateKeyUsage, .biometryCurrentSet]
    }

    public func store(_ bundle: Data) throws {
        try reset()
        let key = try makeEnclaveKey()
        guard let publicKey = SecKeyCopyPublicKey(key) else { throw KeychainError.crypto }
        var error: Unmanaged<CFError>?
        guard let sealed = SecKeyCreateEncryptedData(publicKey, Self.algorithm, bundle as CFData, &error) as Data? else {
            throw KeychainError.crypto
        }
        var attributes = sealedQuery
        attributes[kSecValueData as String] = sealed
        attributes[kSecAttrAccessible as String] = kSecAttrAccessibleWhenUnlockedThisDeviceOnly
        try check(SecItemAdd(attributes as CFDictionary, nil))
    }

    // 사본 데이터 항목에는 생체 인증이 걸려 있지 않아 묻지 않고 있는지만 본다.
    public var exists: Bool {
        SecItemCopyMatching(sealedQuery as CFDictionary, nil) == errSecSuccess
    }

    public func open(reason: String) throws -> Data {
        let context = LAContext()
        context.localizedReason = reason
        var request = keyQuery
        request[kSecReturnRef as String] = kCFBooleanTrue
        request[kSecUseAuthenticationContext as String] = context
        var item: CFTypeRef?
        try check(SecItemCopyMatching(request as CFDictionary, &item))
        guard let item, CFGetTypeID(item) == SecKeyGetTypeID() else { throw KeychainError.missing }
        // swiftlint:disable:next force_cast
        let key = item as! SecKey

        var sealedRequest = sealedQuery
        sealedRequest[kSecReturnData as String] = kCFBooleanTrue
        var sealed: CFTypeRef?
        try check(SecItemCopyMatching(sealedRequest as CFDictionary, &sealed))
        guard let sealed = sealed as? Data else { throw KeychainError.missing }

        var error: Unmanaged<CFError>?
        guard let bundle = SecKeyCreateDecryptedData(key, Self.algorithm, sealed as CFData, &error) as Data? else {
            let code = error.map { CFErrorGetCode($0.takeRetainedValue()) }
            let cancels = [LAError.userCancel.rawValue, LAError.appCancel.rawValue, LAError.systemCancel.rawValue, Int(errSecUserCanceled)]
            if let code, cancels.contains(code) { throw KeychainError.cancelled }
            throw code.map { KeychainError.status(OSStatus(truncatingIfNeeded: $0)) } ?? KeychainError.crypto
        }
        return bundle
    }

    public func reset() throws {
        for query in [sealedQuery, keyQuery] {
            let status = SecItemDelete(query as CFDictionary)
            if status != errSecItemNotFound { try check(status) }
        }
    }

    private func makeEnclaveKey() throws -> SecKey {
        var error: Unmanaged<CFError>?
        guard
            let access = SecAccessControlCreateWithFlags(
                nil,
                kSecAttrAccessibleWhenUnlockedThisDeviceOnly,
                accessFlags,
                &error
            )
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
}

private func check(_ status: OSStatus) throws {
    guard status == errSecSuccess else { throw KeychainError.status(status) }
}
#endif
