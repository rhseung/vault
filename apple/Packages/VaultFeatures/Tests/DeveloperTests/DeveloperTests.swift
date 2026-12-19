#if os(macOS)
import AppKit
import SwiftUI
import Testing
import VaultKit
import VaultUI

@testable import Developer

private let ed25519 = "AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl"

@MainActor
private func model(locked: Bool = false, copied: @escaping @MainActor (String) -> Void = { _ in }) -> DeveloperModel {
    DeveloperModel(agentSocket: "/tmp/vault-test/ssh-agent.sock", copier: copied) { op, _ in
        switch op {
        case "daemon.status":
            return .object(["locked": .bool(locked)])
        case "daemon.ssh.keys":
            return .object([
                "keys": .array([
                    .object([
                        "item": .string("k1"),
                        "title": .string("github-ed25519"),
                        "key": .string(ed25519),
                        "comment": .string("rhseung@mac"),
                        "fingerprint": .string("SHA256:fake-fingerprint-for-tests"),
                    ])
                ])
            ])
        default:
            return .object([:])
        }
    }
}

@MainActor
@Test func listsKeysWithTheirAlgorithmAndCopiesLines() throws {
    var copied: [String] = []
    let developer = model { copied.append($0) }
    developer.refresh()
    let key = try #require(developer.keys.first)
    #expect(key.kind == "Ed25519")
    #expect(key.publicKeyLine == "ssh-ed25519 \(ed25519) rhseung@mac")
    developer.copy(DeveloperModel.gitSetup(key))
    #expect(copied == ["vault ssh git-setup github-ed25519"])
}

@MainActor
@Test func showsNothingWhileLocked() {
    let developer = model(locked: true)
    developer.refresh()
    #expect(developer.locked)
    #expect(developer.keys.isEmpty)
}

@MainActor
@Test func writesDeveloperSnapshots() throws {
    guard let directory = ProcessInfo.processInfo.environment["VAULTUI_SNAPSHOTS"] else { return }
    let folder = URL(fileURLWithPath: directory, isDirectory: true)
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    let developer = model()
    developer.refresh()
    for scheme in [ColorScheme.light, .dark] {
        let name = scheme == .dark ? "dark" : "light"
        let appearance: NSAppearance.Name = scheme == .dark ? .darkAqua : .aqua
        var data: Data?
        NSAppearance(named: appearance)?
            .performAsCurrentDrawingAppearance {
                let view = DeveloperView(model: developer, staticRendering: true)
                    .frame(width: 520)
                    .environment(\.colorScheme, scheme)
                let renderer = ImageRenderer(content: view)
                renderer.scale = 2
                data = renderer.nsImage?.tiffRepresentation
                    .flatMap(NSBitmapImageRep.init(data:))?
                    .representation(using: .png, properties: [:])
            }
        let png = try #require(data)
        try png.write(to: folder.appendingPathComponent("developer-\(name).png"))
    }
}
#endif
