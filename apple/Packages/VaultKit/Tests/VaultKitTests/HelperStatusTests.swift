import Testing
import VaultKit

@Test func helperStatusSurvivesTheDaemon() {
    let status = HelperStatus(
        accessibility: true,
        team: "TEAMID1234",
        terminals: ["com.apple.Terminal": "allowed"],
        secureInputApp: "터미널"
    )
    #expect(HelperStatus(status.json) == status)
    #expect(HelperStatus(.object([:])).running == false)
}

#if os(macOS)
@Test func onlyTerminalsTakeAppleEventInput() {
    #expect(TerminalInput(bundle: "com.apple.Terminal") != nil)
    #expect(TerminalInput(bundle: "com.googlecode.iterm2") != nil)
    #expect(TerminalInput(bundle: "com.apple.Safari") == nil)
}
#endif
