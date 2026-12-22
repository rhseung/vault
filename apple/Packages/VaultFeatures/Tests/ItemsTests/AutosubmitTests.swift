import Testing

@testable import Items

@Test @MainActor func turnsSubmittingAfterFillOff() throws {
    let model = try seededModel()
    #expect(model.autosubmit)
    model.setAutosubmit(false)
    #expect(!model.autosubmit)
}

@Test @MainActor func keepsAWebsitesOwnSubmitChoice() throws {
    let model = try seededModel()
    model.query = "AWS"
    model.beginEditing()
    let index = try #require(model.draft?.fields.firstIndex { $0.kind == "url" })
    model.draft?.fields[index].autosubmit = .never
    model.saveEditing()
    #expect(model.failure == nil)
    let website = model.detail?.fields.first { $0.kind == "url" }
    #expect(website?.autosubmit == false)
}
