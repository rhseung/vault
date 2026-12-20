#if os(macOS)
import AppKit
import SwiftUI
import Testing
import VaultKit
import VaultUI

@testable import Setup

private let installed: Set<String> = ["com.apple.Passwords", "com.1password.1password", "com.google.Chrome"]

@MainActor
private func fakeSystem(home: URL, opened: @escaping @MainActor (String?) -> Void = { _ in }, file: URL? = nil) -> SetupSystem {
    SetupSystem(
        appURL: { installed.contains($0) ? URL(fileURLWithPath: "/Applications/\($0).app") : nil },
        home: home,
        nativeHost: URL(fileURLWithPath: "/Applications/Vault.app/Contents/MacOS/vault-native-host"),
        open: { page, _ in opened(page) },
        pickFile: { _, _ in file }
    )
}

@MainActor
private func scratchHome() throws -> URL {
    let home = FileManager.default.temporaryDirectory.appendingPathComponent("vault-setup-\(UUID().uuidString)")
    let chrome = home.appendingPathComponent("Library/Application Support/Google/Chrome")
    try FileManager.default.createDirectory(at: chrome, withIntermediateDirectories: true)
    try Data("{}".utf8).write(to: chrome.appendingPathComponent("Local State"))
    return home
}

@Test @MainActor func countsFinishedStepsAndKeepsUnlockMethods() throws {
    let group = "test.setup.\(UUID().uuidString)"
    var applied: [UnlockMethods] = []
    let model = SetupModel(appGroup: group, system: fakeSystem(home: try scratchHome()), apply: { applied.append($0) })
    #expect(model.methods == .all)
    #expect(model.sources.map(\.id) == ["apple", "1password", "chrome"])
    #expect(model.browsers.map(\.id) == ["chrome"])
    #expect(model.total == 9)
    model.preview(provider: true, safari: false, codes: false)
    #expect(model.done == 3)
    model.set(.watch, on: false)
    #expect(applied == [.biometry])
    #expect(UnlockMethods.load(appGroup: group) == .biometry)
    #expect(model.done == 2)
}

@Test @MainActor func movesAPasswordManagerThenTurnsItOff() async throws {
    let home = try scratchHome()
    let export = home.appendingPathComponent("Chrome Passwords.csv")
    try Data("name,url,username,password\n".utf8).write(to: export)
    var opened: [String?] = []
    var read: [String] = []
    let model = SetupModel(
        appGroup: "test.setup.\(UUID().uuidString)",
        system: fakeSystem(home: home, opened: { opened.append($0) }, file: export),
        importer: { name, _, _ in
            read.append(name)
            return 42
        }
    )
    let chrome = try #require(model.sources.first { $0.id == "chrome" })
    await model.move(chrome)
    #expect(read == ["Chrome Passwords.csv"])
    #expect(model.moved["chrome"] == 42)
    await model.turnOff(chrome)
    #expect(opened == ["chrome://password-manager/settings"])
    #expect(model.turnedOff.contains("chrome"))
}

@Test @MainActor func connectsABrowserToTheNativeHost() throws {
    let home = try scratchHome()
    let model = SetupModel(appGroup: "test.setup.\(UUID().uuidString)", system: fakeSystem(home: home))
    let chrome = try #require(model.browsers.first)
    model.connect(chrome)
    #expect(model.connected.contains("chrome"))
    let written = try Data(contentsOf: chrome.manifest(home: home))
    let manifest = try #require(try JSONSerialization.jsonObject(with: written) as? [String: Any])
    #expect(manifest["name"] as? String == "me.rhseung.vault")
    #expect(manifest["allowed_origins"] as? [String] == ["chrome-extension://cmffolfnmaeaogioljippiibobnnhmfi/"])
}

// PR 본문에 붙일 설정 화면을 CI에서 뽑는다. VAULTUI_SNAPSHOTS가 없으면 아무것도 하지 않는다.
@Test @MainActor func writesSetupSnapshots() throws {
    guard let directory = ProcessInfo.processInfo.environment["VAULTUI_SNAPSHOTS"] else { return }
    let folder = URL(fileURLWithPath: directory, isDirectory: true)
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    let model = SetupModel(appGroup: "test.setup.snapshot.\(UUID().uuidString)", system: fakeSystem(home: try scratchHome()))
    model.preview(provider: true, safari: false, codes: false, moved: ["apple": 0, "1password": 128], off: ["apple"])
    for scheme in [ColorScheme.light, .dark] {
        let name = scheme == .dark ? "dark" : "light"
        let appearance: NSAppearance.Name = scheme == .dark ? .darkAqua : .aqua
        var data: Data?
        NSAppearance(named: appearance)?
            .performAsCurrentDrawingAppearance {
                let view = SetupView(model: model, staticRendering: true)
                    .background(.token(Tokens.Colors.background))
                    .environment(\.colorScheme, scheme)
                let renderer = ImageRenderer(content: view)
                renderer.scale = 2
                data = renderer.nsImage?.tiffRepresentation
                    .flatMap(NSBitmapImageRep.init(data:))?
                    .representation(using: .png, properties: [:])
            }
        let png = try #require(data)
        try png.write(to: folder.appendingPathComponent("setup-\(name).png"))
    }
}
#endif
