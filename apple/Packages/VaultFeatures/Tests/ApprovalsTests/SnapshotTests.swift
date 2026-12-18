#if os(macOS)
import AppKit
import SwiftUI
import Testing
import VaultUI

@testable import Approvals

@MainActor
@Test func writesPanelSnapshots() throws {
    guard let directory = ProcessInfo.processInfo.environment["VAULTUI_SNAPSHOTS"] else { return }
    let folder = URL(fileURLWithPath: directory, isDirectory: true)
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    let requests = [
        try request(
            #"{"id":"a1","kind":"access","agent":"claude-code","at_ms":1,"#
                + #""project":"/Users/me/dev/folio","secrets":["OPENAI_API_KEY"],"mode":"exec","#
                + #""command":"pnpm dev"}"#
        ),
        try request(#"{"id":"b2","kind":"op","agent":"codex","at_ms":1,"op":"item.create","title":"Stripe","fields":["password"]}"#),
        try request(
            #"{"id":"c3","kind":"secret","agent":"claude-code","at_ms":1,"name":"SENTRY_DSN","#
                + #""description":"에러 수집","project":"/Users/me/dev/folio"}"#
        ),
    ]
    for scheme in [ColorScheme.light, .dark] {
        let name = scheme == .dark ? "dark" : "light"
        let appearance: NSAppearance.Name = scheme == .dark ? .darkAqua : .aqua
        var data: Data?
        NSAppearance(named: appearance)?
            .performAsCurrentDrawingAppearance {
                let panels = VStack(spacing: 16) {
                    ForEach(requests) { ApprovalPanel(request: $0, model: nil, staticRendering: true) }
                }
                .padding(32)
                .background(.token(Tokens.Colors.background))
                .environment(\.colorScheme, scheme)
                let renderer = ImageRenderer(content: panels)
                renderer.scale = 2
                data = renderer.nsImage?.tiffRepresentation
                    .flatMap(NSBitmapImageRep.init(data:))?
                    .representation(using: .png, properties: [:])
            }
        let png = try #require(data)
        try png.write(to: folder.appendingPathComponent("approvals-\(name).png"))
    }
}
#endif
