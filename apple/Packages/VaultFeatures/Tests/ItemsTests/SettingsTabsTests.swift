import Foundation
import Testing
import VaultKit

@testable import Items

@MainActor
@Test func listsThisDeviceAndNoRulesAtFirst() throws {
    let model = try seededModel()
    #expect(model.siteRules().isEmpty)
    #expect(VaultEngine.fillKindName("username") == "아이디")
    #expect(VaultEngine.fillKindName("unknown-kind") == "unknown-kind")
}
