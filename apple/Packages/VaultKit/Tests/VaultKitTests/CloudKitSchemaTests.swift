import Testing
import VaultCore

@testable import VaultKit

@Test func schemaMatchesTheCore() {
    let core = Dictionary(uniqueKeysWithValues: recordTypes().map { ($0.name, $0.fields) })
    let swift = Dictionary(uniqueKeysWithValues: CloudKitSchema.RecordType.allCases.map { ($0.rawValue, $0.fields) })
    #expect(core == swift)
}

@Test func zonesArePrefixed() {
    #expect(CloudKitSchema.zoneName(vault: "abc") == "vault-abc")
}
