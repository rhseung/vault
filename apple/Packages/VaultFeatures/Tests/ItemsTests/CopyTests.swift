import Foundation
import Testing
import VaultUI

@testable import Items

@MainActor
@Test func selectedItemCopiesPasswordUsernameAndCode() throws {
    var copied: [(String, Bool)] = []
    let model = try seededModel { copied.append(($0, $1)) }
    model.selection = model.items.first { $0.title == "GitHub" }?.id
    let copy = try #require(model.selectionCopy)
    #expect(copy.targets == [.selection, .username, .oneTimeCode])
    copy.perform(.selection)
    copy.perform(.username)
    copy.perform(.oneTimeCode)
    #expect(copied.map(\.0).prefix(2) == ["fake-password-1", "rhseung"])
    #expect(copied.map(\.1) == [true, false, true])
    #expect(copied.last?.0.count == 6)
    model.selection = model.items.first { $0.title == "메모" }?.id
    #expect(model.selectionCopy == nil)
}
