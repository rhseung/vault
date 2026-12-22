import Foundation
import Testing

@testable import Items

@Test @MainActor func arrowKeysWalkTheList() throws {
    let model = try seededModel()
    let ids = model.items.map(\.id)
    model.selection = ids[0]
    model.moveSelection(by: 1)
    #expect(model.selection == ids[1])
    model.moveSelection(by: -5)
    #expect(model.selection == ids[0])
    model.selection = ids.last
    model.moveSelection(by: 1)
    #expect(model.selection == ids.last)
}

@Test @MainActor func droppingOnATagTagsEveryDraggedItem() throws {
    let model = try seededModel()
    let ids = Array(model.items.map(\.id).prefix(2))
    model.selection = ids[0]
    model.pick(ids[1], mode: .toggle)
    let payload = model.dragged(ids[1])
    #expect(payload.split(separator: "\n").count == 2)
    model.addTag("work", to: [payload])
    #expect(model.tags.contains("work"))
    model.filter = .tag("work")
    #expect(Set(model.items.map(\.id)) == Set(ids))
}

@Test @MainActor func rightClickOutsideThePickedItemsTargetsOneRow() throws {
    let model = try seededModel()
    let ids = model.items.map(\.id)
    model.selection = ids[0]
    model.pick(ids[1], mode: .toggle)
    model.target(ids[2])
    #expect(model.selection == ids[2])
    #expect(model.picked.isEmpty)
}

@Test @MainActor func favoritesCanComeFirst() throws {
    let key = ItemsModel.favoritesFirstKey
    defer { UserDefaults.standard.removeObject(forKey: key) }
    let model = try seededModel()
    let last = try #require(model.items.last { !$0.favorite })
    model.selection = last.id
    #expect(!model.isFavorite)
    model.toggleFavorite()
    UserDefaults.standard.set(true, forKey: key)
    model.reload()
    let leading = model.items.prefix { $0.favorite }
    #expect(leading.contains { $0.id == last.id })
    #expect(model.items.dropFirst(leading.count).allSatisfy { !$0.favorite })
}

@Test @MainActor func anItemWindowKeepsItsOwnSelection() throws {
    let model = try seededModel()
    let ids = model.items.map(\.id)
    model.selection = ids[0]
    let window = try #require(model.window(for: model.windowKey(ids[1])))
    #expect(window.detail?.id == ids[1])
    #expect(model.selection == ids[0])
    window.selection = ids[1]
    window.trash()
    #expect(window.detail?.id == ids[1])
    #expect(!model.items.contains { $0.id == ids[1] })
    model.lockDown()
    #expect(window.detail == nil)
}

@Test @MainActor func rightClickingTheOnlyPickedRowTargetsIt() throws {
    let model = try seededModel()
    let ids = model.items.map(\.id)
    model.selection = ids[0]
    model.picked = [ids[1]]
    model.target(ids[1])
    #expect(model.selection == ids[1])
    #expect(model.picked.isEmpty)
}
