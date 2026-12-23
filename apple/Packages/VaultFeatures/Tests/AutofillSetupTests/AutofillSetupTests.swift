#if os(macOS)
import SwiftUI
import Testing
import VaultKit
import VaultUI

@testable import AutofillSetup

@MainActor
private final class Recorder {
    var sent: [HelperRequest] = []
    var opened: [URL] = []
}

@MainActor
private func model(_ report: JSONValue, recorder: Recorder = Recorder()) -> AutofillSetupModel {
    AutofillSetupModel(
        os: "27.3",
        send: { recorder.sent.append($0) },
        open: { recorder.opened.append($0) },
        call: { op, _ in
            switch op {
            case "autofill.universal-permission":
                return .object([
                    "name": .string("System & App Protection Override"),
                    "settings_url": .string("x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility"),
                ])
            case "daemon.helper":
                return report
            default:
                return .object([:])
            }
        }
    )
}

private let workingHelper = HelperStatus(
    access: .all,
    team: "TEAMID1234",
    terminals: ["com.apple.Terminal": "allowed", "com.googlecode.iterm2": "not-asked"],
    secureInputApp: "터미널"
).json

@MainActor
@Test func readsTheHelperStatusThroughTheDaemon() throws {
    let setup = model(workingHelper)
    setup.refresh()
    let status = try #require(setup.status)
    #expect(status.access == .all)
    #expect(setup.permissionName == "System & App Protection Override")
    #expect(setup.terminals.map(\.permission) == [.allowed, .notAsked])
    #expect(setup.terminals.map(\.name) == ["터미널", "iTerm"])
}

@MainActor
@Test func changesHelperShortcutsThroughTheDaemon() throws {
    let recorder = Recorder()
    var stored: JSONValue = .object([:])
    let setup = AutofillSetupModel(
        os: "27.3",
        send: { recorder.sent.append($0) },
        open: { _ in },
        call: { op, input in
            switch op {
            case "daemon.shortcuts": return stored
            case "daemon.shortcuts.set":
                if case .object(let new) = input, case .object(var old) = stored {
                    old.merge(new) { $1 }
                    stored = .object(old)
                }
                return stored
            default: return .object([:])
            }
        }
    )
    setup.refresh()
    #expect(setup.shortcuts[.fill]?.title == "⌘\\")
    #expect(setup.shortcuts[.palette]?.title == "⌥⌘\\")
    let space = HelperShortcut(key: 49, modifiers: HelperShortcut.command | HelperShortcut.shift, label: " ")
    setup.setShortcut(.palette, to: space)
    setup.setShortcut(.fill, to: nil)
    #expect(recorder.sent == [.shortcuts, .shortcuts])
    setup.refresh()
    #expect(setup.shortcuts[.palette] == space)
    #expect(setup.shortcuts[.fill] == nil)
    #expect(!HelperShortcut(key: 0, modifiers: HelperShortcut.shift, label: "a").usable)
}

@MainActor
@Test func aStoppedHelperShowsNothingToFix() {
    let setup = model(.object(["running": .bool(false)]))
    setup.refresh()
    #expect(setup.status == nil)
}

@MainActor
@Test func buttonsAskTheHelperOrOpenSettings() throws {
    let recorder = Recorder()
    let setup = model(
        HelperStatus(access: .none, team: nil, terminals: ["com.apple.Terminal": "denied"]).json,
        recorder: recorder
    )
    setup.refresh()
    setup.turnOnAccessibility()
    setup.askTerminal(try #require(setup.terminals.first))
    #expect(recorder.sent == [.askAccessibility])
    #expect(recorder.opened.map(\.absoluteString).last?.hasSuffix("Privacy_Automation") == true)
}

@MainActor
@Test func resettingAlsoOpensSettings() {
    let recorder = Recorder()
    let setup = model(HelperStatus(access: .none, team: "TEAMID1234").json, recorder: recorder)
    setup.refresh()
    setup.resetAccessibility()
    #expect(recorder.sent == [.resetAccessibility])
    #expect(recorder.opened.map(\.absoluteString).last?.hasSuffix("Privacy_Accessibility") == true)
}

@MainActor
@Test func writesAutofillSetupSnapshots() throws {
    guard let directory = ProcessInfo.processInfo.environment["VAULTUI_SNAPSHOTS"] else { return }
    let folder = URL(fileURLWithPath: directory, isDirectory: true)
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    let working = model(workingHelper)
    working.refresh()
    let broken = model(
        HelperStatus(
            access: .none,
            team: nil,
            terminals: ["com.apple.Terminal": "denied"],
            shortcutProblems: [.palette: .taken]
        ).json
    )
    broken.refresh()
    let partial = model(HelperStatus(access: .chosen, team: "TEAMID1234", shortcutProblems: [.fill: .failed]).json)
    partial.refresh()
    for scheme in [ColorScheme.light, .dark] {
        let name = scheme == .dark ? "dark" : "light"
        let appearance: NSAppearance.Name = scheme == .dark ? .darkAqua : .aqua
        var data: Data?
        NSAppearance(named: appearance)?
            .performAsCurrentDrawingAppearance {
                let view = HStack(alignment: .top, spacing: 0) {
                    AutofillSetupView(model: working, staticRendering: true)
                    AutofillSetupView(model: broken, staticRendering: true)
                    AutofillSetupView(model: partial, staticRendering: true)
                }
                .environment(\.colorScheme, scheme)
                let renderer = ImageRenderer(content: view)
                renderer.scale = 2
                data = renderer.nsImage?.tiffRepresentation
                    .flatMap(NSBitmapImageRep.init(data:))?
                    .representation(using: .png, properties: [:])
            }
        let png = try #require(data)
        try png.write(to: folder.appendingPathComponent("autofill-setup-\(name).png"))
    }
}
#endif
