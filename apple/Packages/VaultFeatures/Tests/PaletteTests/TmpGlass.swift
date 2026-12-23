#if os(macOS)
import AppKit
import SwiftUI
import Testing
import VaultKit
import VaultUI

@testable import Palette

@MainActor
private func shoot(_ name: String, _ size: CGSize, _ view: some View) async throws {
    guard let directory = ProcessInfo.processInfo.environment["VAULTUI_SNAPSHOTS"] else { return }
    try FileManager.default.createDirectory(atPath: directory, withIntermediateDirectories: true)
    _ = NSApplication.shared
    let screen = try #require(NSScreen.main)
    for scheme in [ColorScheme.light, .dark] {
        let area = CGRect(x: 10, y: screen.frame.maxY - 40 - size.height, width: size.width, height: size.height)
        var windows: [NSWindow] = []
        for layer in 0..<2 {
            let window = NSWindow(contentRect: area, styleMask: .borderless, backing: .buffered, defer: false)
            window.isReleasedWhenClosed = false
            window.appearance = NSAppearance(named: scheme == .dark ? .darkAqua : .aqua)
            window.level = .floating
            window.isOpaque = false
            window.backgroundColor = .clear
            window.contentView = layer == 0
                ? NSHostingView(rootView: AnyView(LinearGradient(colors: [.orange, .pink, .indigo, .teal], startPoint: .topLeading, endPoint: .bottomTrailing)))
                : NSHostingView(rootView: AnyView(view.frame(width: size.width, height: size.height)))
            window.orderFrontRegardless()
            windows.append(window)
        }
        try await Task.sleep(for: .seconds(1.5))
        let capture = Process()
        capture.executableURL = URL(fileURLWithPath: "/usr/sbin/screencapture")
        capture.arguments = ["-x", "-R\(Int(area.minX)),40,\(Int(size.width)),\(Int(size.height))", "\(directory)/\(name)-\(scheme == .dark ? "dark" : "light").png"]
        try capture.run()
        capture.waitUntilExit()
        windows.forEach { $0.close() }
    }
}

@MainActor
@Test func tmpGlass() async throws {
    let model = PaletteModel(daemon: SnapshotDaemon()) { _ in }
    model.query = "slack"
    for _ in 0..<5 { await Task.yield() }
    try await shoot("tmp-palette", CGSize(width: 640, height: 320), PaletteView(model: model, staticRendering: true))
}
#endif
