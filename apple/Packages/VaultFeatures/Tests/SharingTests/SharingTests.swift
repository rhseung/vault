#if os(macOS)
import AppKit
import SwiftUI
import Testing
import VaultKit
import VaultUI

@testable import Sharing

private func keys(_ byte: UInt8) -> PublicKeys {
    PublicKeys(exchange: Data(repeating: byte, count: 32), signing: Data(repeating: byte &+ 1, count: 32))
}

private let family = SharedVaults.Vault(
    id: "family",
    name: "가족",
    scope: .sharedByMe,
    members: [
        .init(
            id: "member-a", fingerprint: "48213 90127 55302 18846 70921 33015", keys: keys(1), hasKey: true, isMe: true, isOwner: true
        ),
        .init(id: "member-b", fingerprint: "10394 66820 41157 90283 27718 55409", keys: keys(3), hasKey: true, isMe: false, isOwner: false),
        .init(id: "member-c", fingerprint: "73356 02481 98810 46623 11957 80342", keys: keys(5), hasKey: false, isMe: false, isOwner: false),
    ],
    pendingKey: nil,
    isOpen: true
)

private let team = SharedVaults.Vault(
    id: "team",
    name: "공유 금고",
    scope: .sharedWithMe(owner: "_owner"),
    members: [
        .init(id: "member-d", fingerprint: "29910 38472 66105 00938 51274 88316", keys: keys(7), hasKey: false, isMe: false, isOwner: true),
        .init(id: "member-a", fingerprint: "48213 90127 55302 18846 70921 33015", keys: keys(1), hasKey: false, isMe: true, isOwner: false),
    ],
    pendingKey: keys(7),
    isOpen: false
)

@Test func ownersRowsOfferCheckingOnlyToMembersWithoutAKey() {
    let waiting = family.members.filter { !$0.isMe && !$0.hasKey }
    #expect(waiting.map(\.id) == ["member-c"])
    #expect(family.isOwner)
    #expect(!team.isOwner)
}

@MainActor
@Test func snapshots() throws {
    guard let directory = ProcessInfo.processInfo.environment["VAULTUI_SNAPSHOTS"] else { return }
    let folder = URL(fileURLWithPath: directory, isDirectory: true)
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    let number = "10394 29910 38472 41157 48213 55302 66820 90127 90283 18846 27718 55409"
    let scenes: [(String, AnyView)] = [
        ("sharing", AnyView(SharingView(preview: [family, team]).frame(width: 520))),
        ("sharing-number", AnyView(SafetyNumberSheet(number: number, confirm: "같음, 금고 키 보내기", onConfirm: {}, cancel: {}))),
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
            let png = try #require(data)
            try png.write(to: folder.appendingPathComponent("\(scene)-\(name).png"))
        }
    }
}
#endif
