import Foundation
import Testing

@testable import VaultSDK

@Test func readsValuesAndErrors() throws {
    #expect(try Vault.value(from: Data(#"{"ok":{"value":"fake-value"}}"#.utf8)) == "fake-value")
    #expect(throws: VaultError(code: "locked", message: "Vault is locked")) {
        try Vault.value(from: Data(#"{"error":{"code":"locked","message":"Vault is locked"}}"#.utf8))
    }
    #expect(throws: VaultError(code: "needs-approval", message: "approve", approvalID: "ab12")) {
        try Vault.value(from: Data(#"{"needs-approval":{"op":"ref.read","message":"approve","id":"ab12"}}"#.utf8))
    }
}

@Test func writesTheRequest() throws {
    let data = try Vault.request(reference: "vault://dev/db/password", caller: ["caller": "human"])
    #expect(data.last == 0x0A)
    let object = try #require(try JSONSerialization.jsonObject(with: data.dropLast()) as? [String: Any])
    #expect(object["op"] as? String == "ref.read")
    #expect((object["input"] as? [String: String])?["ref"] == "vault://dev/db/password")
}

@Test func findsTheSocketAndCaller() {
    #expect(Vault.socketPath(environment: ["HOME": "/Users/me"]) == "/Users/me/.vault/vaultd.sock")
    #expect(Vault.socketPath(environment: ["VAULT_SOCKET": "/tmp/v.sock"]) == "/tmp/v.sock")
    #expect(Vault.caller(environment: ["CLAUDECODE": "1"]) == ["caller": "agent", "name": "claude-code"])
}

@Test func reportsAMissingDaemon() {
    #expect(throws: VaultError(code: "unavailable", message: "vaultd is not running")) {
        try Vault.resolve("vault://a/b/c", socket: "/nonexistent/vault.sock", environment: [:])
    }
}
