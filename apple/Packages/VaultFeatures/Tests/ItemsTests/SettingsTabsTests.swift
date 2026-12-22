import Foundation
import Testing
import VaultKit

@testable import Items

@MainActor
@Test func listsThisDeviceAndNoRulesAtFirst() throws {
    let model = try seededModel()
    let start = model.siteRules()
    #expect(start.rules.isEmpty && start.neverSave.isEmpty)
    #expect(VaultEngine.fillKindName("username") == "아이디")
    #expect(VaultEngine.fillKindName("unknown-kind") == "unknown-kind")
}
