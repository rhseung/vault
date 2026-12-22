#if !os(watchOS)
import Foundation
import Testing

@testable import VaultKit

@Test func passkeySignalsUseTheCoreShape() throws {
    let signal = PasskeySignal.accepted(rpId: "example.com", userHandle: Data("octo".utf8), credentials: [Data([0xFB, 0xFF])])
    let object = try #require(JSONSerialization.jsonObject(with: JSONEncoder().encode(signal)) as? [String: Any])
    #expect(object["signal"] as? String == "accepted")
    #expect(object["rp_id"] as? String == "example.com")
    #expect(object["user_handle"] as? String == "b2N0bw")
    #expect(object["credential_ids"] as? [String] == ["-_8"])
    #expect(object["name"] == nil)
}

@MainActor
@Test func signalsWaitUntilTheVaultOpens() throws {
    let directory = FileManager.default.temporaryDirectory.appending(path: UUID().uuidString)
    defer { try? FileManager.default.removeItem(at: directory) }
    let vault = SharedVault(directory: directory, device: "test")
    vault.report(.unknown(rpId: "example.com", credential: Data([1, 2, 3])))
    let waiting = try FileManager.default.contentsOfDirectory(atPath: directory.appending(path: "signals").path)
    #expect(waiting.count == 1)
}
#endif
