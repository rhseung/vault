#if os(macOS)
import SwiftUI
import VaultUI

// SSH 키와 에이전트, Git 서명, CLI와 에이전트 연결. 활성 grant와 감사 기록은 활동 기록 창에 있다.
public struct DeveloperView: View {
    private let model: DeveloperModel
    private let staticRendering: Bool

    public init(model: DeveloperModel, staticRendering: Bool = false) {
        self.model = model
        self.staticRendering = staticRendering
    }

    public var body: some View {
        Group {
            if staticRendering {
                content
            } else {
                ScrollView { content }
            }
        }
        .frame(minWidth: 460, minHeight: 420, alignment: .top)
        .background(.token(Tokens.Colors.background))
        .task {
            guard !staticRendering else { return }
            model.refresh()
        }
    }

    private var content: some View {
        VStack(alignment: .leading, spacing: Tokens.Space.sectionGap) {
            if model.unavailable {
                notice("Vault 데몬이 꺼져 있음")
            } else if model.locked {
                notice("Vault 잠김")
            } else {
                keys
            }
            FieldGroup("SSH 에이전트") {
                CopyFieldRow("SSH_AUTH_SOCK", value: model.socketDisplay, copy: { model.copy(model.shellLine) })
            }
            FieldGroup("명령") {
                ForEach(DeveloperModel.commands, id: \.command) { entry in
                    CommandRow(label: entry.label, command: entry.command) { model.copy(entry.command) }
                }
            }
        }
        .padding(Tokens.Space.sectionGap)
    }

    @ViewBuilder private var keys: some View {
        FieldGroup("SSH 키") {
            if model.keys.isEmpty {
                FieldRow("SSH 키") {
                    Text("없음").foregroundStyle(.token(Tokens.Colors.textSecondary))
                }
            }
            ForEach(model.keys) { key in
                SSHKeyRow(
                    key: key,
                    copyKey: { model.copy(key.publicKeyLine) },
                    copyGitSetup: { model.copy(DeveloperModel.gitSetup(key)) }
                )
            }
        }
    }

    private func notice(_ text: String) -> some View {
        Text(text)
            .tokenFont(Tokens.Fonts.bodyStrong)
            .foregroundStyle(.token(Tokens.Colors.textSecondary))
            .frame(maxWidth: .infinity, minHeight: 80)
            .cardSurface()
    }
}

struct SSHKeyRow: View {
    let key: SSHKey
    let copyKey: () -> Void
    let copyGitSetup: () -> Void

    var body: some View {
        FieldRow(key.kind) {
            VStack(alignment: .leading, spacing: 2) {
                Text(key.title.isEmpty ? key.comment : key.title)
                    .tokenFont(Tokens.Fonts.bodyStrong)
                Text(key.fingerprint)
                    .tokenFont(Tokens.Fonts.code)
                    .foregroundStyle(.token(Tokens.Colors.textSecondary))
            }
        } actions: {
            Button("공개키 복사", action: copyKey)
                .buttonStyle(.capsule())
            Button("Git 서명", action: copyGitSetup)
                .buttonStyle(.capsule(.plain))
                .help(DeveloperModel.gitSetup(key))
        }
    }
}

struct CommandRow: View {
    let label: String
    let command: String
    let copy: () -> Void
    @State private var copied = false

    var body: some View {
        FieldRow(copied ? "복사됨" : label, highlighted: copied) {
            Text(command).tokenFont(Tokens.Fonts.code)
        }
        .contentShape(Rectangle())
        .onTapGesture {
            copy()
            copied = true
            Task { @MainActor in
                try? await Task.sleep(for: .seconds(1.2))
                copied = false
            }
        }
        .accessibilityAddTraits(.isButton)
    }
}
#endif
