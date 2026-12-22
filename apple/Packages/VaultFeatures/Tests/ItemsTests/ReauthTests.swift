import Testing

@testable import Items

@Test @MainActor func asksAgainBeforeShowingAFieldMarkedForReauth() async throws {
    let model = try seededModel()
    var asked: [String] = []
    var answer = false
    model.confirm = { reason in
        asked.append(reason)
        return answer
    }
    model.query = "AWS"
    model.beginEditing()
    let index = try #require(model.draft?.fields.firstIndex { $0.id == "password" })
    model.draft?.fields[index].reauth = true
    model.saveEditing()
    let password = try #require(model.detail?.fields.first { $0.id == "password" })
    #expect(password.reauth == true)

    model.toggleReveal(password)
    for _ in 0..<10 { await Task.yield() }
    #expect(model.revealed["password"] == nil)
    answer = true
    model.toggleReveal(password)
    for _ in 0..<10 { await Task.yield() }
    #expect(model.revealed["password"] == "fake-password-2")
    #expect(asked.count == 2)

    let username = try #require(model.detail?.fields.first { $0.id == "username" })
    model.copy(username)
    #expect(asked.count == 2)
}
