import CryptoKit
import Foundation
import Security

// 업데이트 서명 키를 로그인 키체인에 두고, 달라는 쪽만 표준 출력으로 낸다. 잃어버리면 이미 깔린 앱은 새 업데이트를 받지 못한다.
let query: [CFString: Any] = [
    kSecClass: kSecClassGenericPassword,
    kSecAttrService: "me.rhseung.vault.sparkle",
    kSecAttrAccount: "ed25519",
]

func fail(_ status: OSStatus) -> Never {
    FileHandle.standardError.write(Data("키체인 오류 \(status)\n".utf8))
    exit(1)
}

func storedKey() throws -> Curve25519.Signing.PrivateKey {
    var item: CFTypeRef?
    let found = SecItemCopyMatching(query.merging([kSecReturnData: true]) { $1 } as CFDictionary, &item)
    if found == errSecSuccess, let data = item as? Data {
        return try Curve25519.Signing.PrivateKey(rawRepresentation: data)
    }
    guard found == errSecItemNotFound else { fail(found) }
    let key = Curve25519.Signing.PrivateKey()
    let attributes: [CFString: Any] = [kSecValueData: key.rawRepresentation, kSecAttrLabel: "Vault 업데이트 서명 키"]
    let added = SecItemAdd(query.merging(attributes) { $1 } as CFDictionary, nil)
    guard added == errSecSuccess else { fail(added) }
    return key
}

let key = try storedKey()
let output = CommandLine.arguments.last == "private" ? key.rawRepresentation : key.publicKey.rawRepresentation
FileHandle.standardOutput.write(Data(output.base64EncodedString().utf8))
