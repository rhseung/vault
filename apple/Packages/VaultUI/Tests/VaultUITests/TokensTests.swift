import Testing
import VaultUI

@Test func accentIsJade() {
    #expect(Tokens.Colors.accent == Token.Color(light: "#1F7A63", dark: "#3FC49A"))
}

@Test func parsesOpaqueHex() {
    #expect(Token.RGBA(hex: "#FF8000") == Token.RGBA(red: 1, green: 128.0 / 255, blue: 0, alpha: 1))
}

@Test func parsesHexWithAlpha() {
    #expect(Token.RGBA(hex: "#00000080")?.alpha == 128.0 / 255)
}

@Test(arguments: ["", "1F7A63", "#1F7A6", "#GGGGGG", "#1F7A63000"])
func rejectsMalformedHex(_ hex: String) {
    #expect(Token.RGBA(hex: hex) == nil)
}

@Test func everyColorTokenParses() {
    let colors = [
        Tokens.Colors.accent, Tokens.Colors.accentIcon, Tokens.Colors.accentSoft, Tokens.Colors.accentText,
        Tokens.Colors.background, Tokens.Colors.card, Tokens.Colors.danger, Tokens.Colors.dangerSoft, Tokens.Colors.fill,
        Tokens.Colors.onAccent, Tokens.Colors.outline, Tokens.Colors.selection, Tokens.Colors.separator, Tokens.Colors.sidebar,
        Tokens.Colors.sidebarEdge, Tokens.Colors.sidebarSelection, Tokens.Colors.success, Tokens.Colors.successSoft, Tokens.Colors.text,
        Tokens.Colors.textSecondary, Tokens.Colors.textTertiary, Tokens.Colors.toast, Tokens.Colors.warning,
        Tokens.Colors.warningSoft, Tokens.Colors.sidebarCard, Tokens.Colors.sidebarCardEdge,
    ]
    for color in colors {
        #expect(Token.RGBA(hex: color.light) != nil)
        #expect(Token.RGBA(hex: color.dark) != nil)
    }
}

@Test func codeIsMonoAndNumbersAreTabular() {
    #expect(Tokens.Fonts.code.mono)
    #expect(Tokens.Fonts.number.tabular)
    #expect(!Tokens.Fonts.number.mono)
}

@Test func fieldRowIsFiftyTwoHigh() {
    #expect(Tokens.Space.row == 52)
    #expect(Tokens.Space.listPadding == Tokens.Size.panelInset)
    #expect(Tokens.Radius.listItem == Tokens.Radius.windowInner - Tokens.Space.listPadding)
}

@Test func countdownRingWarmsAsTimeRunsOut() {
    #expect(CountdownRing.tint(remaining: 25) == Tokens.Colors.countdownFresh)
    #expect(CountdownRing.tint(remaining: 10) == Tokens.Colors.countdownFresh)
    #expect(CountdownRing.tint(remaining: 5) == Tokens.Colors.countdownSoon)
    #expect(CountdownRing.tint(remaining: 0) == Tokens.Colors.countdownLate)
    let middle = CountdownRing.tint(remaining: 7.5)
    #expect(middle != Tokens.Colors.countdownFresh && middle != Tokens.Colors.countdownSoon)
}

@Test func nestedCornersShareACenter() {
    #expect(Tokens.Radius.windowInner == Tokens.Radius.window - Tokens.Size.panelInset)
    #expect(Tokens.Radius.listIcon == Tokens.Radius.listItem - Tokens.Space.listItemVertical)
    #expect(Tokens.Radius.headerIcon == (Tokens.Size.headerIcon * Tokens.Radius.listIcon / Tokens.Size.listIcon).rounded())
}
