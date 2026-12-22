import Testing

@testable import VaultKit

@Test func suggestsPasswordsThatFollowFormRules() throws {
    let open = try PasswordSuggestions.make(host: nil, rules: nil, confirmRules: nil, quirks: nil)
    #expect(open.map(\.kind) == [.strong, .alphanumeric, .passphrase])
    let strict = try PasswordSuggestions.make(
        host: nil,
        rules: "minlength: 10; maxlength: 12; required: digit;",
        confirmRules: nil,
        quirks: nil
    )
    #expect(strict.allSatisfy { (10...12).contains($0.value.count) })
}
