import Testing
import VaultKit

@testable import Items

@Test @MainActor func cancellingANewItemLeavesNothingBehind() throws {
    let model = try seededModel()
    let before = model.allCount
    model.create(type: "login", title: "")
    #expect(model.isEditing)
    #expect(model.allCount == before + 1)
    model.cancelEditing()
    #expect(!model.isEditing)
    #expect(model.allCount == before)
    #expect(model.trashCount == 0)
}

@Test @MainActor func cancellingAnEditKeepsTheItem() throws {
    let model = try seededModel()
    let before = model.allCount
    model.selection = model.items.first?.id
    model.beginEditing()
    model.cancelEditing()
    #expect(model.allCount == before)
}

@Test @MainActor func emptiesTheTrash() throws {
    let model = try seededModel()
    let before = model.allCount
    model.selection = model.items.first?.id
    model.trash()
    #expect(model.trashCount == 1)
    #expect(TrashSweeper.oldTrash(in: model.engine).isEmpty)
    model.emptyTrash()
    #expect(model.trashCount == 0)
    #expect(model.allCount == before - 1)
}
