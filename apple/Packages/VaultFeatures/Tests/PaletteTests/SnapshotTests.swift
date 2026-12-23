#if os(macOS)
import AppKit
import SwiftUI
import Testing
import VaultKit
import VaultUI

@testable import Palette

private struct ClosedDaemon: DaemonCalling {
    func call(_ op: String, input: JSONValue) throws -> JSONValue { throw DaemonError.failed(code: "locked", message: "") }
    func callApproved(_ op: String, input: JSONValue, timeout: Duration) throws -> JSONValue { try call(op, input: input) }
}

// PR 본문에 붙일 팔레트를 CI에서 뽑는다. VAULTUI_SNAPSHOTS가 없으면 아무것도 하지 않는다.
@MainActor
@Test func writesPaletteSnapshots() async throws {
    guard let directory = ProcessInfo.processInfo.environment["VAULTUI_SNAPSHOTS"] else { return }
    let folder = URL(fileURLWithPath: directory, isDirectory: true)
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    let model = PaletteModel(daemon: SnapshotDaemon()) { _ in }
    model.query = "slack"
    for _ in 0..<5 { await Task.yield() }
    let locked = PaletteModel(daemon: ClosedDaemon()) { _ in }
    locked.reset()
    for _ in 0..<5 { await Task.yield() }
    for scheme in [ColorScheme.light, .dark] {
        let name = scheme == .dark ? "dark" : "light"
        let appearance: NSAppearance.Name = scheme == .dark ? .darkAqua : .aqua
        var data: Data?
        NSAppearance(named: appearance)?
            .performAsCurrentDrawingAppearance {
                let view = VStack(spacing: 40) {
                    PaletteView(model: model, staticRendering: true)
                    PaletteView(model: locked, staticRendering: true)
                }
                .padding(40)
                .background(Color(nsColor: .windowBackgroundColor))
                .environment(\.colorScheme, scheme)
                let renderer = ImageRenderer(content: view)
                renderer.scale = 2
                data = renderer.nsImage?.tiffRepresentation
                    .flatMap(NSBitmapImageRep.init(data:))?
                    .representation(using: .png, properties: [:])
            }
        let png = try #require(data)
        try png.write(to: folder.appendingPathComponent("palette-\(name).png"))
    }
}
#endif
