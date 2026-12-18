import Foundation
import Testing
import VaultKit

private struct CreateInput: Encodable {
    let type: String
    let title: String
}

private struct IdInput: Encodable {
    let id: String
}

private struct Created: Decodable {
    let id: String
}

private struct Fetched: Decodable {
    let title: String
}

@Test func exposesRegistries() {
    #expect(!VaultEngine.version.isEmpty)
    #expect(VaultEngine.itemTypes.contains { $0.id == "login" && !$0.fields.isEmpty })
    #expect(VaultEngine.ops.contains { $0.id == "item.create" })
}

@Test func createsAndReadsAnItem() throws {
    let engine = VaultEngine(device: "test")
    let created = try engine.run("item.create", input: CreateInput(type: "login", title: "Example"))
    #expect(created.effects.count == 1)
    let id = try JSONDecoder().decode(Created.self, from: created.output).id
    let fetched = try engine.run("item.get", input: IdInput(id: id))
    #expect(try JSONDecoder().decode(Fetched.self, from: fetched.output).title == "Example")
}

@Test func agentsNeedApproval() {
    let engine = VaultEngine(device: "test")
    #expect(throws: CoreError.self) {
        try engine.run("item.create", input: CreateInput(type: "login", title: "x"), caller: .agent("claude"))
    }
}
