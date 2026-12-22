#if os(macOS)
import SwiftUI
import VaultKit
import VaultUI

public struct AutofillSetupView: View {
    private let model: AutofillSetupModel
    private let staticRendering: Bool

    public init(model: AutofillSetupModel, staticRendering: Bool = false) {
        self.model = model
        self.staticRendering = staticRendering
    }

    public var body: some View {
        VStack(alignment: .leading, spacing: Tokens.Space.sectionGap) {
            FieldGroup("단축키") {
                shortcutRow("자동완성", .fill)
                shortcutRow("입력 팔레트", .palette)
            }
            if let status = model.status {
                FieldGroup("자동완성 권한") {
                    accessibility(status)
                    if status.team == nil {
                        FieldRow("서명", text: "임시 서명") {}
                    }
                    if let app = status.secureInputApp {
                        FieldRow("보안 입력", text: app) {}
                    }
                }
                if !model.terminals.isEmpty {
                    FieldGroup("터미널 sudo") {
                        ForEach(model.terminals) { row in
                            FieldRow(row.name, text: Self.text(row.permission)) {
                                terminalAction(row)
                            }
                        }
                    }
                }
            } else {
                Text("자동완성 헬퍼 꺼짐")
                    .tokenFont(Tokens.Fonts.bodyStrong)
                    .foregroundStyle(.token(Tokens.Colors.textSecondary))
                    .frame(maxWidth: .infinity, minHeight: 80)
                    .cardSurface()
            }
        }
        .padding(Tokens.Space.sectionGap)
        .frame(width: 420, alignment: .top)
        .background(.token(Tokens.Colors.background))
        .task {
            guard !staticRendering else { return }
            while !Task.isCancelled {
                await model.poll()
                try? await Task.sleep(for: .seconds(2))
            }
        }
    }

    private func shortcutRow(_ label: String, _ name: HelperShortcut.Name) -> some View {
        FieldRow(label, text: model.shortcuts[name]?.title ?? "없음") {
            if !staticRendering {
                ShortcutRecorder { model.setShortcut(name, to: $0) }
            }
        }
    }

    @ViewBuilder
    private func accessibility(_ status: HelperStatus) -> some View {
        FieldRow(model.permissionName, text: status.accessibility ? "허용됨" : "꺼짐") {
            if status.accessibility {
                Button("다시 켜기") { model.resetAccessibility() }
                    .buttonStyle(.capsule())
            } else {
                Button("켜기") { model.turnOnAccessibility() }
                    .buttonStyle(.capsule(.primary))
            }
        }
    }

    @ViewBuilder
    private func terminalAction(_ row: TerminalRow) -> some View {
        switch row.permission {
        case .notAsked:
            Button("허용") { model.askTerminal(row) }
                .buttonStyle(.capsule(.primary))
        case .denied:
            Button("설정 열기") { model.askTerminal(row) }
                .buttonStyle(.capsule())
        case .allowed, .notRunning:
            EmptyView()
        }
    }

    static func text(_ permission: TerminalInput.Permission) -> String {
        switch permission {
        case .allowed: "허용됨"
        case .denied: "거부됨"
        case .notAsked: "묻기 전"
        case .notRunning: "꺼져 있음"
        }
    }
}
#endif
