#if os(macOS)
import SwiftUI
import VaultUI

// 활성 grant와 감사 기록은 활동 기록 창에 있다.
public struct DeveloperView: View {
    private let model: DeveloperModel
    private let staticRendering: Bool
    private let initialProfile: String?

    public init(model: DeveloperModel, staticRendering: Bool = false, profile: String? = nil) {
        self.model = model
        self.staticRendering = staticRendering
        initialProfile = profile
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

    @ViewBuilder private var content: some View {
        if let project = model.projects.first(where: { $0.id == model.selectedProject }) {
            ProjectView(
                project: project,
                back: { model.selectedProject = nil },
                forget: { model.forget(project) },
                profile: initialProfile
            )
            .padding(Tokens.Space.sectionGap)
        } else {
            tools
        }
    }

    private var tools: some View {
        VStack(alignment: .leading, spacing: Tokens.Space.sectionGap) {
            if !model.unavailable {
                ProjectList(model: model)
            }
            if model.unavailable {
                notice("Vault 데몬이 꺼져 있음")
            } else if model.locked {
                notice("Vault 잠김")
            } else {
                keys
            }
            if !model.unavailable {
                agents
            }
            FieldGroup("SSH 에이전트") {
                FieldRow("로그인할 때 시작") {
                    Toggle("로그인할 때 시작", isOn: Binding(get: { model.agentAtLogin }, set: { model.setAgentAtLogin($0) }))
                        .labelsHidden()
                        .toggleStyle(.vaultSwitch)
                        .frame(maxWidth: .infinity, alignment: .trailing)
                }
                CopyFieldRow("SSH_AUTH_SOCK", value: model.socketDisplay, copy: { model.copy(model.shellLine) })
            }
            FieldGroup("명령") {
                ForEach(DeveloperModel.commands, id: \.command) { entry in
                    CommandRow(
                        entry: entry,
                        runnable: entry.run == .terminal || (entry.run == .zshrc && !model.hookInstalled),
                        copy: { model.copy(entry.command) },
                        run: { model.run(entry) }
                    )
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

    private var agents: some View {
        FieldGroup("에이전트") {
            if model.agents.isEmpty {
                FieldRow("에이전트") {
                    Text("없음").foregroundStyle(.token(Tokens.Colors.textSecondary))
                }
            }
            ForEach(model.agents) { agent in
                AgentRow(agent: agent, seen: model.seen(agent), active: agent.isActive(at: model.refreshedAt))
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

struct AgentRow: View {
    let agent: ConnectedAgent
    let seen: String
    let active: Bool

    var body: some View {
        FieldRow(seen, highlighted: active) {
            HStack(spacing: Tokens.Space.grid * 2) {
                Text(agent.name)
                    .tokenFont(Tokens.Fonts.bodyStrong)
                    .frame(maxWidth: .infinity, alignment: .leading)
                Text(agent.lastOp)
                    .tokenFont(Tokens.Fonts.code)
                    .foregroundStyle(.token(Tokens.Colors.textSecondary))
                    .lineLimit(1)
            }
        }
    }
}

struct CommandRow: View {
    let entry: DeveloperCommand
    let runnable: Bool
    let copy: () -> Void
    let run: () -> Void
    @State private var copied = false

    var body: some View {
        FieldRow(copied ? "복사됨" : entry.label, highlighted: copied) {
            Text(entry.command).tokenFont(Tokens.Fonts.code)
        } actions: {
            if runnable {
                Button(entry.run == .zshrc ? "zshrc에 추가" : "실행", action: run)
                    .buttonStyle(.capsule(.plain))
            }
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
