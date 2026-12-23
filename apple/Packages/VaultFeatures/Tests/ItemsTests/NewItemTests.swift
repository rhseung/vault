import Foundation
import Testing
import VaultKit
import VaultUI

@testable import Items

@MainActor
private func set(_ model: ItemsModel, _ id: String, _ value: String) throws {
    let index = try #require(model.draft?.fields.firstIndex { $0.id == id })
    model.draft?.fields[index].value = value
}

@Test @MainActor func aNewLoginStartsWithItsFields() throws {
    let model = try seededModel()
    model.create(type: "login", title: "")
    let draft = try #require(model.draft)
    #expect(draft.fields(in: nil).map(\.label) == ["아이디", "비밀번호", "웹사이트", "메모"])
    #expect(draft.fields(in: "two-factor").map(\.id) == ["otp", "recovery-codes"])
    #expect(model.missingFields.isEmpty)
}

// 파일만 있는 타입은 없다. 빈 아이템만 칸 없이 시작한다.
@Test @MainActor func everyTypeStartsWithFields() throws {
    let model = try seededModel()
    for type in ItemsModel.newItemTypes where type.id != "blank" {
        model.create(type: type.id, title: "")
        #expect(model.draft?.fields.isEmpty == false, "\(type.id)")
        model.cancelEditing()
    }
}

@Test @MainActor func savesOnlyTheFilledFields() throws {
    let model = try seededModel()
    model.create(type: "login", title: "")
    model.draft?.title = "Example"
    try set(model, "password", "fake-password-9")
    try set(model, "username", "octo")
    model.saveEditing()
    #expect(model.failure == nil)
    #expect(model.detail?.title == "Example")
    #expect(model.detail?.fields.map(\.id) == ["username", "password"])
    #expect(model.detail?.fields.contains(where: \.custom) == false)
    #expect(model.detail?.sections.isEmpty == true)
    #expect(try model.allConcealedValues()["password"] == "fake-password-9")
}

@Test @MainActor func savesTemplateSectionsAndSettings() throws {
    let model = try seededModel()
    model.create(type: "login", title: "Example")
    try set(model, "recovery-codes", "fake1-aaaa\nfake2-bbbb\nfake3-cccc")
    try set(model, "website", "https://example.com")
    let website = try #require(model.draft?.fields.firstIndex { $0.id == "website" })
    model.draft?.fields[website].urlMatch = .host
    model.draft?.fields[website].label = "주소"
    model.addField(.text, section: "two-factor")
    let custom = try #require(model.draft?.fields.last)
    try set(model, custom.id, "가짜 값")
    model.saveEditing()
    #expect(model.failure == nil)
    let detail = try #require(model.detail)
    #expect(detail.sections.map(\.id) == ["two-factor"])
    #expect(detail.fields.first { $0.id == "website" }?.urlMatch == "host")
    #expect(detail.fields.first { $0.id == "website" }?.label == "주소")
    #expect(detail.fields.filter { $0.section == "two-factor" }.map(\.kind) == ["recovery-codes", "text"])
}

@Test @MainActor func unreadableCodesKeepTheDraftAndCanBeFixed() throws {
    let model = try seededModel()
    model.create(type: "login", title: "Example")
    try set(model, "username", "octo")
    try set(model, "recovery-codes", "코드: fake-1234")
    model.addField(.text, section: nil)
    let custom = try #require(model.draft?.fields.last)
    try set(model, custom.id, "가짜 값")
    model.saveEditing()
    #expect(model.failure == "복구 코드 읽지 못함")
    #expect(model.draft?.fields.first?.value == "octo")
    try set(model, "recovery-codes", "fake1-aaaa\nfake2-bbbb")
    model.saveEditing()
    #expect(model.failure == nil)
    #expect(model.detail?.fields.count == 3)
}

@Test @MainActor func replacesCodesRemovedAndAddedAgain() throws {
    let model = try seededModel()
    model.create(type: "login", title: "Example")
    try set(model, "recovery-codes", "fake1-aaaa\nfake2-bbbb")
    model.saveEditing()
    let before = try model.allConcealedValues()["recovery-codes"]

    func replace(with text: String) throws {
        model.beginEditing()
        model.removeField("recovery-codes")
        model.addField(try #require(model.missingFields.first { $0.id == "recovery-codes" }))
        try set(model, "recovery-codes", text)
        model.saveEditing()
    }
    try replace(with: "코드: fake-1234")
    #expect(model.failure == "복구 코드 읽지 못함")
    model.cancelEditing()
    #expect(try model.allConcealedValues()["recovery-codes"] == before)

    try replace(with: "fake3-cccc")
    #expect(model.failure == nil)
    let after = try model.allConcealedValues()["recovery-codes"]
    #expect(after?.contains("fake3-cccc") == true)
    #expect(after?.contains("fake1-aaaa") == false)
}

@Test func clearedNamesAreEmpty() {
    #expect(JSONFields.encode(["family": "", "given": ""]).isEmpty)
}

@Test @MainActor func movesAFieldIntoAnUnusedTemplateSection() throws {
    let model = try seededModel()
    model.create(type: "login", title: "Example")
    try set(model, "website", "https://example.com")
    model.moveField("website", toSection: "two-factor")
    model.saveEditing()
    #expect(model.failure == nil)
    #expect(model.draft == nil)
    #expect(model.detail?.fields.first { $0.id == "website" }?.section == "two-factor")
}

@Test @MainActor func creatingWhileEditingKeepsTheDraft() throws {
    let model = try seededModel()
    model.create(type: "login", title: "")
    try set(model, "username", "octo")
    let count = model.allCount
    model.create(type: "card", title: "")
    #expect(model.draft?.fields.first?.value == "octo")
    #expect(model.allCount == count)
}

@Test @MainActor func offersMissingFieldsOnAnExistingItem() throws {
    let model = try seededModel()
    model.selection = model.items.first { $0.title == "카카오" }?.id
    model.beginEditing()
    #expect(model.missingFields.map(\.id) == ["website", "otp", "recovery-codes", "notes"])
    let website = try #require(model.missingFields.first)
    model.addField(website)
    try set(model, "website", "https://kakao.com")
    model.saveEditing()
    #expect(model.failure == nil)
    #expect(model.detail?.website == "kakao.com")
}

@Test @MainActor func creatingWhileSearchingKeepsTheNewItemOpen() throws {
    let model = try seededModel()
    model.query = "GitHub"
    model.create(type: "login", title: "")
    #expect(model.draft?.isNew == true)
    #expect(model.detail?.title.isEmpty == true)
}

@Test @MainActor func theNewItemMenuStartsWithLogin() {
    let ids = ItemsModel.newItemTypes.map(\.id)
    #expect(ids.prefix(2) == ["login", "card"])
    #expect(Set(ids) == Set(VaultEngine.itemTypes.map(\.id)))
}

#if os(macOS)
@Test @MainActor func writesNewItemSnapshots() throws {
    guard let directory = ProcessInfo.processInfo.environment["VAULTUI_SNAPSHOTS"] else { return }
    let folder = URL(fileURLWithPath: directory, isDirectory: true)
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    let model = try seededModel()
    let normal = CGSize(width: Tokens.Size.windowWidth, height: Tokens.Size.windowHeight)
    let small = CGSize(width: Tokens.Size.windowMinWidth, height: Tokens.Size.windowMinHeight)
    for type in ["login", "card", "wifi", "identity"] {
        model.create(type: type, title: "")
        try writeLive("mac-new-\(type)", size: normal, to: folder) { VaultWindow(model: model, opaque: true) }
        if type == "login" {
            try writeLive("mac-new-login-small", size: small, to: folder) { VaultWindow(model: model, opaque: true) }
        }
        model.cancelEditing()
    }
}
#endif
