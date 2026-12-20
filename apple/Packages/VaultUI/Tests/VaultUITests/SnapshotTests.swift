#if os(macOS)
import AppKit
import SwiftUI
import Testing
import VaultUI

// PR 본문에 붙일 화면을 CI에서 뽑는다. VAULTUI_SNAPSHOTS가 없으면 아무것도 하지 않는다.
@MainActor
@Test func writesComponentSnapshots() throws {
    guard let directory = ProcessInfo.processInfo.environment["VAULTUI_SNAPSHOTS"] else { return }
    let folder = URL(fileURLWithPath: directory, isDirectory: true)
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    for scheme in [ColorScheme.light, .dark] {
        let name = scheme == .dark ? "dark" : "light"
        let appearance: NSAppearance.Name = scheme == .dark ? .darkAqua : .aqua
        var data: Data?
        NSAppearance(named: appearance)?
            .performAsCurrentDrawingAppearance {
                let renderer = ImageRenderer(content: Gallery().environment(\.colorScheme, scheme))
                renderer.scale = 2
                data = renderer.nsImage?.tiffRepresentation
                    .flatMap(NSBitmapImageRep.init(data:))?
                    .representation(using: .png, properties: [:])
            }
        let png = try #require(data)
        try png.write(to: folder.appendingPathComponent("vaultui-\(name).png"))
        var rings: Data?
        NSAppearance(named: appearance)?
            .performAsCurrentDrawingAppearance {
                let renderer = ImageRenderer(content: RingStrip().environment(\.colorScheme, scheme))
                renderer.scale = 2
                rings = renderer.nsImage?.tiffRepresentation
                    .flatMap(NSBitmapImageRep.init(data:))?
                    .representation(using: .png, properties: [:])
            }
        try #require(rings).write(to: folder.appendingPathComponent("countdown-\(name).png"))
    }
}

private struct RingStrip: View {
    var body: some View {
        HStack(spacing: 18) {
            ForEach([28.0, 14, 10, 8.5, 7, 5, 3.5, 2, 0.8], id: \.self) { remaining in
                VStack(spacing: 6) {
                    CountdownRing(remaining: remaining, period: 30, size: 28)
                    Text("\(Int(remaining.rounded(.up)))초")
                        .tokenFont(Tokens.Fonts.secondary)
                        .foregroundStyle(.token(Tokens.Colors.textSecondary))
                }
            }
        }
        .padding(20)
        .background(.token(Tokens.Colors.background))
    }
}

private struct Gallery: View {
    var body: some View {
        HStack(alignment: .top, spacing: 24) {
            VStack(alignment: .leading, spacing: 16) {
                ListSurface {
                    ListRow("GitHub", subtitle: "rhseung", selected: true) {
                        MonogramIcon("G", background: Color(red: 0.14, green: 0.16, blue: 0.18))
                    }
                    ListRow("토스", subtitle: "010-0000-0000") {
                        MonogramIcon("T", background: Color(red: 0.19, green: 0.51, blue: 0.96))
                    }
                    ListRow("연세 메일", subtitle: "test@example.com") {
                        MonogramIcon("Y", background: .token(Tokens.Colors.accent))
                    }
                }
                ListSurface {
                    MenuRow("비밀번호 만들기", systemImage: "key", trailing: "⌘G")
                    MenuDivider()
                    MenuRow("이 사이트 아이템 보기", systemImage: "globe")
                }
                Toast("비밀번호를 복사했습니다") { Text("90초") }
                PanelCard(
                    "GitHub 토큰을 쓰려고 합니다",
                    subtitle: "claude-code",
                    primary: PanelAction("허용", systemImage: "touchid") {},
                    secondary: PanelAction("거절") {}
                ) {
                    FieldGroup {
                        FieldRow("범위") { Text("vault://개인/GitHub/token") }
                        FieldRow("기간") { Text("이 세션") }
                    }
                }
            }
            .frame(width: Tokens.Size.panel)
            VStack(alignment: .leading, spacing: 16) {
                FieldGroup("로그인") {
                    CopyFieldRow("아이디", value: "rhseung") {}
                    CopyFieldRow("비밀번호", value: "Tr0ub4dor&3", concealed: true) {}
                    FieldRow("복사됨", highlighted: true) { Text("482 913") }
                }
                FieldGroup("크게 보기") {
                    LargeType("Tr0ub4dor&3", columns: 6)
                        .padding(12)
                }
                HStack(spacing: 8) {
                    Button("채우기") {}.buttonStyle(.capsule(.primary))
                    Button("복사") {}.buttonStyle(.capsule())
                    Button("취소") {}.buttonStyle(.capsule(.plain))
                    Button("삭제") {}.buttonStyle(.capsule(.destructive))
                }
                HStack(spacing: 6) {
                    Tag("개인")
                    Tag("공유", tone: .accent)
                    Tag("곧 만료", tone: .warning)
                    Tag("유출됨", tone: .danger)
                    Tag("확인됨", tone: .success)
                }
            }
            .frame(width: 320)
            SidebarColumn {
                SidebarSection("금고")
                SidebarRow("전체", systemImage: "tray.full", count: 128, selected: true)
                SidebarRow("로그인", systemImage: "person.badge.key", count: 96)
                SidebarRow("카드", systemImage: "creditcard", count: 4)
                SidebarRow("신분증", systemImage: "person.text.rectangle", count: 3)
            }
            .frame(width: Tokens.Size.sidebar, height: 260)
        }
        .padding(24)
        .background(.token(Tokens.Colors.background))
    }
}
#endif
