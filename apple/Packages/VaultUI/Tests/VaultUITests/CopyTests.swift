import SwiftUI
import Testing

@testable import VaultUI

@MainActor
struct CopyTests {
    @Test func masksEveryValueToTheSameLength() {
        #expect(CopyFieldRow<EmptyView>.mask("a") == CopyFieldRow<EmptyView>.mask(String(repeating: "x", count: 40)))
    }

    @Test func runsOnlyTheTargetsItOffers() {
        var calls: [CopyTarget] = []
        let action = CopyAction(targets: [.selection, .username]) { calls.append($0) }
        action.perform(.selection)
        action.perform(.oneTimeCode)
        action.perform(.username)
        #expect(calls == [.selection, .username])
    }

    @Test func colorsDigitsAndSymbolsApart() {
        #expect(LargeType.color(of: "7") == Tokens.Colors.accentText)
        #expect(LargeType.color(of: "a") == Tokens.Colors.text)
        #expect(LargeType.color(of: "&") == Tokens.Colors.warning)
    }
}
