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
    let modes: [(String, NSAppearance.Name, ColorScheme)] = [
        ("light", .aqua, .light),
        ("dark", .darkAqua, .dark),
    ]
    for (name, appearance, scheme) in modes {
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
            }
            .frame(width: 300)
            VStack(alignment: .leading, spacing: 16) {
                FieldGroup("로그인") {
                    FieldRow("아이디") { Text("rhseung") }
                    FieldRow("비밀번호", text: "••••••••••••") {
                        Button {
                        } label: {
                            Image(systemName: "eye")
                        }
                        .buttonStyle(.icon)
                        .accessibilityLabel("보기")
                    }
                    FieldRow("일회용 코드") { Text("482 913") }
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
            FloatingSidebar {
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
