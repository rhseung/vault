#if os(macOS)
import AppKit
import Foundation
import SwiftUI
import Testing
import VaultUI

@testable import TextInsert

private let json = """
    {"items":[
      {"item":"a","title":"운전면허증","type":"driver-license","fields":[
        {"id":"number","label":"면허 번호","concealed":false},
        {"id":"serial","label":"암호 일련번호","concealed":true}]},
      {"item":"b","title":"국민은행","type":"bank-account","fields":[
        {"id":"account","label":"계좌 번호","concealed":false},
        {"id":"pin","label":"PIN","concealed":true}]},
      {"item":"c","title":"OpenAI","type":"api-credential","fields":[
        {"id":"credential","label":"API 키","concealed":true}]}
    ]}
    """

private struct Listing: Decodable {
    let items: [InsertItem]
}

private func items() throws -> [InsertItem] {
    try JSONDecoder().decode(Listing.self, from: Data(json.utf8)).items
}

@Test func decodesTheProviderListing() throws {
    let listed = try items()
    #expect(listed.map(\.title) == ["운전면허증", "국민은행", "OpenAI"])
    #expect(listed[1].fields.map(\.id) == ["account", "pin"])
    #expect(listed[2].fields[0].concealed)
}

@MainActor
@Test func writesTextPickerSnapshots() throws {
    guard let directory = ProcessInfo.processInfo.environment["VAULTUI_SNAPSHOTS"] else { return }
    let folder = URL(fileURLWithPath: directory, isDirectory: true)
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    let listed = try items()
    for scheme in [ColorScheme.light, .dark] {
        let name = scheme == .dark ? "dark" : "light"
        let appearance: NSAppearance.Name = scheme == .dark ? .darkAqua : .aqua
        var data: Data?
        NSAppearance(named: appearance)?
            .performAsCurrentDrawingAppearance {
                let view = HStack(alignment: .top, spacing: 0) {
                    TextPickerView(items: listed, staticRendering: true, pick: { _, _ in }, cancel: {})
                    TextPickerView(items: listed, opened: listed[1], staticRendering: true, pick: { _, _ in }, cancel: {})
                }
                .frame(width: 720, height: 300)
                .environment(\.colorScheme, scheme)
                let renderer = ImageRenderer(content: view)
                renderer.scale = 2
                data = renderer.nsImage?.tiffRepresentation
                    .flatMap(NSBitmapImageRep.init(data:))?
                    .representation(using: .png, properties: [:])
            }
        let png = try #require(data)
        try png.write(to: folder.appendingPathComponent("text-insert-\(name).png"))
    }
}
#endif
