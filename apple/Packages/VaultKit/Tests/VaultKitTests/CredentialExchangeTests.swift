#if os(macOS) || os(iOS)
import AuthenticationServices
import Foundation
import Testing
import VaultKit

private struct CreateLogin: Encodable {
    let type = "login"
    let title: String
    let fields: [String: String]
}

@Test func exportedCredentialsImportIntoAnotherVault() throws {
    let mac = VaultEngine(device: "mac")
    _ = try mac.createAccount(rootKey: Data(repeating: 1, count: 32), account: "acct")
    _ = try mac.run("item.create", input: CreateLogin(title: "GitHub", fields: ["username": "octo", "password": "pw"]))

    let exported = try CredentialExchange.exportedData(engine: mac, account: "acct", userName: "me", email: "me@example.test")
    #expect(exported.skipped.isEmpty)
    #expect(exported.data.accounts.first?.items.first?.title == "GitHub")

    let received = try CredentialExchange.received(from: exported.data)
    let phone = VaultEngine(device: "phone")
    _ = try phone.createAccount(rootKey: Data(repeating: 2, count: 32), account: "other")
    let preview = try JSONSerialization.jsonObject(with: try CredentialExchange.preview(received, engine: phone).output) as? [String: Any]
    #expect(preview?["total"] as? Int == 1)
    let applied = try CredentialExchange.apply(received, engine: phone)
    #expect(!applied.effects.isEmpty)
}
#endif
