import Testing
import VaultKit

#if os(macOS)
import Carbon.HIToolbox
#endif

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
    let free = ShortcutRegistration(shortcut, id: 1)
    #expect(free.problem == nil)
    free.remove()
    var held: EventHotKeyRef?
    let id = EventHotKeyID(signature: 0x5445_5354, id: 9)
    let status = RegisterEventHotKey(
        shortcut.key,
        shortcut.modifiers,
        id,
        GetApplicationEventTarget(),
        OptionBits(kEventHotKeyExclusive),
        &held
    )
    #expect(status == noErr)
    let taken = ShortcutRegistration(shortcut, id: 2)
    #expect(taken.problem == .taken)
    taken.remove()
    if let held { UnregisterEventHotKey(held) }
}

@Test func onlyTerminalsTakeAppleEventInput() {
    #expect(TerminalInput(bundle: "com.apple.Terminal") != nil)
    #expect(TerminalInput(bundle: "com.googlecode.iterm2") != nil)
    #expect(TerminalInput(bundle: "com.apple.Safari") == nil)
}
#endif
