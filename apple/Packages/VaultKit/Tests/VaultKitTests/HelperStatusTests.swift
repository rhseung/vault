import Testing
import VaultKit

@Test func helperStatusSurvivesTheDaemon() {
    let status = HelperStatus(
        access: .chosen,
        team: "TEAMID1234",
        terminals: ["com.apple.Terminal": "allowed"],
        secureInputApp: "터미널",
        shortcutProblems: [.palette: .taken]
    )
    #expect(HelperStatus(status.json) == status)
    #expect(HelperStatus(.object([:])).running == false)
}

#if os(macOS)
@MainActor
@Test func aTakenShortcutIsReported() {
    let shortcut = HelperShortcut(
        key: 0x69,
        modifiers: HelperShortcut.command | HelperShortcut.control | HelperShortcut.option | HelperShortcut.shift,
        label: "F13"
    )
    let first = ShortcutRegistration(shortcut, id: 1)
    #expect(first.problem == nil)
    let second = ShortcutRegistration(shortcut, id: 2)
    #expect(second.problem == .taken)
    first.remove()
    second.remove()
}

@Test func onlyTerminalsTakeAppleEventInput() {
    #expect(TerminalInput(bundle: "com.apple.Terminal") != nil)
    #expect(TerminalInput(bundle: "com.googlecode.iterm2") != nil)
    #expect(TerminalInput(bundle: "com.apple.Safari") == nil)
}
#endif
