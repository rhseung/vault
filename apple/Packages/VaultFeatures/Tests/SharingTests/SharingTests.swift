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

private struct Flags {
    var hasKey = false
    var isMe = false
    var isOwner = false
}

private func member(_ id: String, _ fingerprint: String, _ key: UInt8, _ flags: Flags) -> SharedVaults.Member {
    .init(id: id, fingerprint: fingerprint, keys: keys(key), hasKey: flags.hasKey, isMe: flags.isMe, isOwner: flags.isOwner)
}

private var family: SharedVaults.Vault {
    SharedVaults.Vault(
        id: "family",
        name: "가족",
        scope: .sharedByMe,
        members: [
            member("member-a", "48213 90127 55302 18846 70921 33015", 1, Flags(hasKey: true, isMe: true, isOwner: true)),
            member("member-b", "10394 66820 41157 90283 27718 55409", 3, Flags(hasKey: true, isMe: false, isOwner: false)),
            member("member-c", "73356 02481 98810 46623 11957 80342", 5, Flags(hasKey: false, isMe: false, isOwner: false)),
        ],
        pendingKey: nil,
        isOpen: true
    )
}

private var team: SharedVaults.Vault {
    SharedVaults.Vault(
        id: "team",
        name: "공유 금고",
        scope: .sharedWithMe(owner: "_owner"),
        members: [
            member("member-d", "29910 38472 66105 00938 51274 88316", 7, Flags(hasKey: false, isMe: false, isOwner: true)),
            member("member-a", "48213 90127 55302 18846 70921 33015", 1, Flags(hasKey: false, isMe: true, isOwner: false)),
        ],
        pendingKey: keys(7),
        isOpen: false
    )
}

private var emergency: some View {
    EmergencyView(
        contacts: [
            EmergencyAccess.Contact(
                id: "emergency-a",
                fingerprint: "10394 66820 41157 90283 27718 55409",
                keys: keys(3),
                waitHours: 48,
                state: .waiting(releaseAtMs: 1_798_700_400_000),
                released: false
            ),
            EmergencyAccess.Contact(
                id: "emergency-b",
                fingerprint: "73356 02481 98810 46623 11957 80342",
                keys: keys(5),
                waitHours: 168,
                state: .idle,
                released: false
            ),
        ],
        grantors: [
            EmergencyAccess.Grantor(
                id: "emergency-c",
                fingerprint: "29910 38472 66105 00938 51274 88316",
                keys: keys(7),
                waitHours: 72,
                state: .idle,
                shareURL: nil
            )
        ]
    )
    .padding(Tokens.Space.sectionGap)
    .background(.token(Tokens.Colors.background))
    .environment(\.locale, Locale(identifier: "ko_KR"))
    .environment(\.timeZone, TimeZone(identifier: "Asia/Seoul") ?? .current)
}

@Test func waitLabelsReadAsDaysFromThreeDays() {
    #expect(ContactRow.label(48) == "48시간 대기")
    #expect(ContactRow.label(168) == "7일 대기")
}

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
        ("emergency", AnyView(emergency.frame(width: 520))),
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
