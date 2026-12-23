#if os(macOS)
import AppKit
import SwiftUI
import Testing

@testable import VaultUI

// 유리는 창 서버가 뒤 창과 섞어 그리므로 ImageRenderer와 cacheDisplay에는 나오지 않는다. 화면을 그대로 찍는다.
@MainActor
@Test func writesGlassSnapshots() async throws {
    guard let directory = ProcessInfo.processInfo.environment["VAULTUI_SNAPSHOTS"] else { return }
    let folder = URL(fileURLWithPath: directory, isDirectory: true)
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    _ = NSApplication.shared
    let screen = try #require(NSScreen.main)
    let size = CGSize(width: 900, height: 420)
    let area = CGRect(x: 40, y: screen.frame.maxY - 60 - size.height, width: size.width, height: size.height)
    for scheme in [ColorScheme.light, .dark] {
        let appearance = NSAppearance(named: scheme == .dark ? .darkAqua : .aqua)
        let backdrop = NSWindow(contentRect: area, styleMask: .borderless, backing: .buffered, defer: false)
        backdrop.isReleasedWhenClosed = false
        backdrop.appearance = appearance
        backdrop.level = .floating
        backdrop.contentView = NSHostingView(rootView: Backdrop())
        backdrop.orderFrontRegardless()
        let host = NSHostingView(rootView: SamplePanels().padding(PanelStack.shadowRoom))
        let panel = FloatingPanel(content: host)
        panel.appearance = appearance
        panel.setContentSize(host.fittingSize)
        panel.setFrameOrigin(CGPoint(x: area.midX - host.fittingSize.width / 2, y: area.midY - host.fittingSize.height / 2))
        panel.orderFrontRegardless()
        panel.makeKey()
        try await Task.sleep(for: .seconds(1))
        let capture = Process()
        capture.executableURL = URL(fileURLWithPath: "/usr/sbin/screencapture")
        let region = "\(Int(area.minX)),\(Int(screen.frame.maxY - area.maxY)),\(Int(area.width)),\(Int(area.height))"
        let file = folder.appendingPathComponent("glass-\(scheme == .dark ? "dark" : "light").png")
        capture.arguments = ["-x", "-R\(region)", file.path]
        try capture.run()
        capture.waitUntilExit()
        panel.close()
        backdrop.close()
    }
}

private struct SamplePanels: View {
    var body: some View {
        HStack(alignment: .top, spacing: 32) {
            PanelCard(
                "GitHub 토큰을 쓰려고 합니다",
                subtitle: "claude-code",
                primary: PanelAction("허용", systemImage: "touchid") {},
                secondary: PanelAction("거절") {}
            ) {
                FieldGroup {
                    FieldRow("범위") { Text("vault://개인/GitHub/token") }
                    FieldRow("기간") {
                        SegmentBar(selection: .constant(0), options: [(0, "한 번"), (1, "이 세션"), (2, "8시간")])
                    }
                }
            }
            VStack(spacing: 24) {
                PanelCard("2단계 인증 추가", subtitle: "github.com", primary: PanelAction("완료") {}) {
                    ListSurface {
                        ListRow("GitHub", subtitle: "test", selected: true) {
                            ItemIcon(type: "login", title: "GitHub")
                        } trailing: {
                            CountdownRing(remaining: 20, period: 30, size: 16)
                        }
                        ListRow("카드", subtitle: "0000") {
                            ItemIcon(type: "card", title: "카드", color: "orange")
                        } trailing: {
                            Tag("곧 만료", tone: .warning)
                        }
                    }
                }
                Toast("비밀번호를 복사했습니다") { Text("90초") }
            }
        }
    }
}

private struct Backdrop: View {
    @Environment(\.colorScheme) private var scheme

    var body: some View {
        ZStack {
            LinearGradient(colors: [.orange, .pink, .indigo, .teal], startPoint: .topLeading, endPoint: .bottomTrailing)
            VStack(alignment: .leading, spacing: 6) {
                ForEach(0..<18, id: \.self) { line in
                    Text("\(line + 1)  let panel = FloatingPanel(content: host)  // 뒤 창의 글자가 유리에 비친다")
                        .font(.system(size: 13))
                }
            }
            .padding(16)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(scheme == .dark ? Color.black : .white)
            .padding(.top, 60)
            .padding(.leading, 220)
        }
    }
}
#endif
