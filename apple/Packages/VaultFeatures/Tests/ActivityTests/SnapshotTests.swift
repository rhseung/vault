#if os(macOS)
import AppKit
import SwiftUI
import Testing
import VaultKit
import VaultUI

@testable import Activity

@MainActor
@Test func writesActivitySnapshots() throws {
    guard let directory = ProcessInfo.processInfo.environment["VAULTUI_SNAPSHOTS"] else { return }
    let folder = URL(fileURLWithPath: directory, isDirectory: true)
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    let now = Date().timeIntervalSince1970 * 1000
    let entries = [
        try entry(
            0,
            #"{"at_ms":\#(now - 60_000),"agent":"claude-code","op":"daemon.use","#
                + #""outcome":"ok","detail":{"secrets":["OPENAI_API_KEY"]}}"#
        ),
        try entry(
            1,
            #"{"at_ms":\#(now - 120_000),"agent":"codex","op":"daemon.use","outcome":"denied","#
                + #""detail":{"secrets":["STRIPE_SECRET_KEY"]}}"#
        ),
        try entry(
            2,
            #"{"at_ms":\#(now - 600_000),"agent":null,"op":"ref.read","outcome":"ok","#
                + #""detail":{"ref":"vault://dev/github/token"}}"#
        ),
    ]
    let grant = JSONValue.object([
        "id": .string("g1"),
        "agent": .string("claude-code"),
        "project": .string("/Users/me/dev/folio"),
        "secrets": .array([.string("OPENAI_API_KEY")]),
        "expires_ms": .number(now + 8 * 3_600_000 - 60_000),
    ])
    let model = ActivityModel(entries: entries, grants: [ActiveGrant(grant)].compactMap { $0 })
    for scheme in [ColorScheme.light, .dark] {
        let name = scheme == .dark ? "dark" : "light"
        let appearance: NSAppearance.Name = scheme == .dark ? .darkAqua : .aqua
        var data: Data?
        NSAppearance(named: appearance)?
            .performAsCurrentDrawingAppearance {
                let view = ActivityView(model: model, staticRendering: true)
                    .frame(width: 460)
                    .environment(\.colorScheme, scheme)
                let renderer = ImageRenderer(content: view)
                renderer.scale = 2
                data = renderer.nsImage?.tiffRepresentation
                    .flatMap(NSBitmapImageRep.init(data:))?
                    .representation(using: .png, properties: [:])
            }
        let png = try #require(data)
        try png.write(to: folder.appendingPathComponent("activity-\(name).png"))
    }
}
#endif
