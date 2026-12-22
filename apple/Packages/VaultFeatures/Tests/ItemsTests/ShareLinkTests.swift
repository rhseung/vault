#if os(macOS)
import AppKit
import SwiftUI
import Testing
import VaultUI

@testable import Items

@Test func linkDurationsReadInHoursThenDays() {
    #expect(ShareLinkSheet.label(1) == "1시간")
    #expect(ShareLinkSheet.label(24) == "1일")
    #expect(ShareLinkSheet.label(24 * 30) == "30일")
}

@MainActor
@Test func writesShareLinkSnapshots() throws {
    guard let directory = ProcessInfo.processInfo.environment["VAULTUI_SNAPSHOTS"] else { return }
    let folder = URL(fileURLWithPath: directory, isDirectory: true)
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    let made = URL(string: "https://rhseung.github.io/vault/s/#a72uowqxpwekcxfhvdclc3lliu.YoNnaIB_-JZ21iZz_sB6OzJCcFohwdG3DYF9yT7AgB0")
    let scenes: [(String, ShareLinkSheet)] = [
        ("share-link", ShareLinkSheet(model: nil, title: "집 Wi-Fi", close: {})),
        ("share-link-made", ShareLinkSheet(model: nil, title: "집 Wi-Fi", preview: made, close: {})),
    ]
    for (scene, view) in scenes {
        for scheme in [ColorScheme.light, .dark] {
            let name = scheme == .dark ? "dark" : "light"
            let appearance: NSAppearance.Name = scheme == .dark ? .darkAqua : .aqua
            var data: Data?
            NSAppearance(named: appearance)?
                .performAsCurrentDrawingAppearance {
                    let renderer = ImageRenderer(content: view.environment(\.colorScheme, scheme))
                    renderer.scale = 2
                    data = renderer.nsImage?.tiffRepresentation
                        .flatMap(NSBitmapImageRep.init(data:))?
                        .representation(using: .png, properties: [:])
                }
            try #require(data).write(to: folder.appendingPathComponent("\(scene)-\(name).png"))
        }
    }
}
#endif
