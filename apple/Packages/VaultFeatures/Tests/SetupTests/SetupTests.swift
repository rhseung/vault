#if os(macOS)
import AppKit
import SwiftUI
import Testing
import VaultKit
import VaultUI

@testable import Setup

@Test @MainActor func countsFinishedStepsAndKeepsUnlockMethods() {
    let group = "test.setup.\(UUID().uuidString)"
    var applied: [UnlockMethods] = []
    let model = SetupModel(appGroup: group) { applied.append($0) }
    #expect(model.methods == .all)
    model.preview(provider: true, safari: false, imported: true, codes: false)
    #expect(model.done == 4)
    model.set(.watch, on: false)
    #expect(applied == [.biometry])
    #expect(UnlockMethods.load(appGroup: group) == .biometry)
    #expect(model.done == 3)
}

// PR 본문에 붙일 설정 화면을 CI에서 뽑는다. VAULTUI_SNAPSHOTS가 없으면 아무것도 하지 않는다.
@Test @MainActor func writesSetupSnapshots() throws {
    guard let directory = ProcessInfo.processInfo.environment["VAULTUI_SNAPSHOTS"] else { return }
    let folder = URL(fileURLWithPath: directory, isDirectory: true)
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    let model = SetupModel(appGroup: "test.setup.snapshot")
    model.preview(provider: true, safari: false, imported: true, codes: false)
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
