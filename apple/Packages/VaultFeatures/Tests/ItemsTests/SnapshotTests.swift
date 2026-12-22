#if os(macOS)
import AppKit
import SwiftUI
import Testing
import VaultUI

@testable import Items

// PR 본문에 붙일 맥 창을 CI에서 뽑는다. VAULTUI_SNAPSHOTS가 없으면 아무것도 하지 않는다.
@MainActor
@Test func writesWindowSnapshots() throws {
    guard let directory = ProcessInfo.processInfo.environment["VAULTUI_SNAPSHOTS"] else { return }
    let folder = URL(fileURLWithPath: directory, isDirectory: true)
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    let model = try seededModel()
    for (scene, filter) in [("mac-window", ItemFilter.all), ("mac-security", .atRisk)] {
        model.filter = filter
        model.selection = model.items.first { $0.title == "GitHub" }?.id
        try write(model, scene: scene, to: folder)
    }
}

@MainActor
private func write(_ model: ItemsModel, scene: String, to folder: URL) throws {
    for scheme in [ColorScheme.light, .dark] {
        let name = scheme == .dark ? "dark" : "light"
        let appearance: NSAppearance.Name = scheme == .dark ? .darkAqua : .aqua
        var data: Data?
        NSAppearance(named: appearance)?
            .performAsCurrentDrawingAppearance {
                let window = VaultWindow(model: model, staticRendering: true)
                    .frame(width: Tokens.Size.windowWidth, height: Tokens.Size.windowHeight)
                    .environment(\.colorScheme, scheme)
                let renderer = ImageRenderer(content: window)
                renderer.scale = 2
                data = renderer.nsImage?.tiffRepresentation
                    .flatMap(NSBitmapImageRep.init(data:))?
                    .representation(using: .png, properties: [:])
            }
        let png = try #require(data)
        try png.write(to: folder.appendingPathComponent("\(scene)-\(name).png"))
        var palette: Data?
        NSAppearance(named: appearance)?
            .performAsCurrentDrawingAppearance {
                let view = ItemColorPalette(type: "login", title: "AWS", current: "orange") { _ in }
                    .background(.token(Tokens.Colors.card))
                    .environment(\.colorScheme, scheme)
                let renderer = ImageRenderer(content: view)
                renderer.scale = 2
                palette = renderer.nsImage?.tiffRepresentation
                    .flatMap(NSBitmapImageRep.init(data:))?
                    .representation(using: .png, properties: [:])
            }
        try #require(palette).write(to: folder.appendingPathComponent("item-colors-\(name).png"))
    }
}
#endif
