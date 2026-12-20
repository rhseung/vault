#if os(macOS)
import AppKit
import SwiftUI
import Testing
import VaultKit
import VaultUI

@testable import Developer

private let testNow = Date(timeIntervalSince1970: 1_798_000_000)

private func agentJSON(_ name: String, secondsAgo: Double, op: String) -> JSONValue {
    .object([
        "name": .string(name),
        "last_ms": .number((testNow.timeIntervalSince1970 - secondsAgo) * 1000),
        "calls": .number(3),
        "last_op": .string(op),
    ])
}

private let ed25519 = "AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl"

private let scratchZshrc = FileManager.default.temporaryDirectory.appendingPathComponent("vault-test-zshrc-\(UUID().uuidString)")

@MainActor
private func model(
    locked: Bool = false,
    zshrc: URL = scratchZshrc,
    copied: @escaping @MainActor (String) -> Void = { _ in },
    ran: @escaping @MainActor (String) -> Void = { _ in }
) -> DeveloperModel {
    DeveloperModel(
        agentSocket: "/tmp/vault-test/ssh-agent.sock",
        zshrc: zshrc,
        copier: copied,
        terminal: ran,
        clock: { testNow },
        call: { op, _ in
            switch op {
            case "daemon.agents":
                return .object([
                    "agents": .array([
                        agentJSON("claude-code", secondsAgo: 40, op: "daemon.use"),
                        agentJSON("codex", secondsAgo: 3 * 60 * 60, op: "daemon.grant.list"),
                    ])
                ])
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
    )
}

@MainActor
@Test func listsKeysWithTheirAlgorithmAndCopiesLines() throws {
    var copied: [String] = []
    let developer = model(copied: { copied.append($0) })
    developer.refresh()
    let key = try #require(developer.keys.first)
    #expect(key.kind == "Ed25519")
    #expect(key.publicKeyLine == "ssh-ed25519 \(ed25519) rhseung@mac")
    developer.copy(DeveloperModel.gitSetup(key))
    #expect(copied == ["vault ssh git-setup github-ed25519"])
}

@MainActor
@Test func agentsThatCalledLatelyCountAsConnected() throws {
    let developer = model()
    developer.refresh()
    #expect(developer.agents.map(\.name) == ["claude-code", "codex"])
    let recent = try #require(developer.agents.first)
    let old = try #require(developer.agents.last)
    #expect(developer.seen(recent) == "연결됨")
    #expect(developer.seen(old) == "3시간 전")
}

@MainActor
@Test func runsCommandsInTheTerminalAndAddsTheShellHookOnce() throws {
    let zshrc = FileManager.default.temporaryDirectory.appendingPathComponent("vault-test-zshrc-\(UUID().uuidString)")
    try "export EDITOR=vim".write(to: zshrc, atomically: true, encoding: .utf8)
    defer { try? FileManager.default.removeItem(at: zshrc) }
    var ran: [String] = []
    let developer = model(zshrc: zshrc, ran: { ran.append($0) })
    developer.refresh()
    #expect(!developer.hookInstalled)
    for entry in DeveloperModel.commands {
        developer.run(entry)
    }
    developer.run(DeveloperModel.commands[3])
    #expect(ran == ["vault ssh agent", "vault agent setup claude-code"])
    #expect(developer.hookInstalled)
    let written = try String(contentsOf: zshrc, encoding: .utf8)
    #expect(written == "export EDITOR=vim\n\(DeveloperModel.shellHook)\n")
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
