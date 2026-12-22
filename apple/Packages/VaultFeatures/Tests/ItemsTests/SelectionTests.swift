import Foundation
import Testing
import VaultKit
import VaultUI

@testable import Items

@MainActor
@Test func picksRangesAndActsOnAll() throws {
    let model = try seededModel()
    model.sort = .title
    let ids = model.items.map(\.id)
    model.selection = ids[0]
    model.pick(ids[2], mode: .range)
    #expect(model.picked == Set(ids[0...2]))
    model.pick(ids[1], mode: .toggle)
    #expect(model.picked == [ids[0], ids[2]])
    #expect(model.isPickingMany)
    model.favoritePicked(true)
    #expect(model.items.filter(\.favorite).count >= 2)
    let total = model.allCount
    model.trashPicked()
    #expect(model.allCount == total - 2)
}

@MainActor
@Test func movesItemsBetweenVaults() async throws {
    let model = try seededModel()
    let team = VaultEngine(device: "test", vault: "team", sharingKeysWith: model.engine)
    model.setVaults([VaultChoice(id: "team", name: "가족")]) { id in
        id == "team" ? VaultBinding(engine: team) { _ in } : nil
    }
    let github = try #require(model.items.first { $0.title == "GitHub" })
    let total = model.allCount
    model.selection = github.id
    await model.move(to: "team")
    #expect(model.failure == nil)
    #expect(model.allCount == total - 1)
    model.open(vault: "team")
    #expect(model.items.map(\.id) == [github.id])
}

#if os(macOS)
@MainActor
@Test func writesPickedSnapshot() throws {
    guard let directory = ProcessInfo.processInfo.environment["VAULTUI_SNAPSHOTS"] else { return }
    let model = try seededModel()
    model.sort = .title
    let ids = model.items.map(\.id)
    model.selection = ids[0]
    model.pick(ids[2], mode: .range)
    try write(model, scene: "mac-picked", icons: .none, to: URL(fileURLWithPath: directory, isDirectory: true))
}
#endif
