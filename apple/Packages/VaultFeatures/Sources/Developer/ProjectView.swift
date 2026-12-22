#if os(macOS)
import AppKit
import SwiftUI
import VaultUI

struct ProjectList: View {
    let model: DeveloperModel

    var body: some View {
        FieldGroup("프로젝트") {
            ForEach(model.projects) { project in
                ProjectRow(project: project) { model.selectedProject = project.id }
            }
            FieldRow(model.projectProblem ?? "vault.toml 폴더", highlighted: false) {
                Text(model.projects.isEmpty ? "없음" : "다른 프로젝트")
                    .foregroundStyle(.token(Tokens.Colors.textSecondary))
            } actions: {
                Button("추가", action: pickFolder)
                    .buttonStyle(.capsule(.plain))
            }
        }
    }

    private func pickFolder() {
        let panel = NSOpenPanel()
        panel.canChooseDirectories = true
        panel.canChooseFiles = false
        panel.allowsMultipleSelection = false
        panel.prompt = "추가"
        guard panel.runModal() == .OK, let folder = panel.url else { return }
        model.addProject(folder)
    }
}

struct ProjectRow: View {
    let project: Project
    let open: () -> Void

    var body: some View {
        FieldRow(project.displayPath) {
            Text(project.name).tokenFont(Tokens.Fonts.bodyStrong)
        } actions: {
            if !project.expiring.isEmpty {
                Tag("만료 임박 \(project.expiring.count)", tone: .warning)
            }
            Text("키 \(project.keys.count)개")
                .tokenFont(Tokens.Fonts.label)
                .foregroundStyle(.token(Tokens.Colors.textSecondary))
            Image(systemName: "chevron.right")
                .foregroundStyle(.token(Tokens.Colors.textTertiary))
                .accessibilityHidden(true)
        }
        .contentShape(Rectangle())
        .onTapGesture(perform: open)
        .accessibilityAddTraits(.isButton)
    }
}

struct ProjectView: View {
    let project: Project
    let back: () -> Void
    let forget: () -> Void
    @State private var profile: String?

    init(project: Project, back: @escaping () -> Void, forget: @escaping () -> Void, profile: String? = nil) {
        self.project = project
        self.back = back
        self.forget = forget
        _profile = State(initialValue: profile)
    }

    var body: some View {
        VStack(alignment: .leading, spacing: Tokens.Space.sectionGap) {
            header
            if let error = project.error {
                FieldGroup {
                    FieldRow("vault.toml") {
                        Text(error).lineLimit(nil)
                    }
                }
            } else {
                if !project.profiles.isEmpty {
                    profiles
                }
                FieldGroup("키") {
                    if project.keys.isEmpty {
                        FieldRow("키") {
                            Text("없음").foregroundStyle(.token(Tokens.Colors.textSecondary))
                        }
                    }
                    ForEach(project.keys) { key in
                        ProjectKeyRow(key: key, profile: profile)
                    }
                }
            }
        }
    }

    private var header: some View {
        HStack(spacing: Tokens.Space.grid * 2) {
            Button(action: back) {
                Label("프로젝트", systemImage: "chevron.left")
            }
            .buttonStyle(.capsule())
            VStack(alignment: .leading, spacing: 2) {
                Text(project.name).tokenFont(Tokens.Fonts.bodyStrong)
                Text(project.displayPath)
                    .tokenFont(Tokens.Fonts.label)
                    .foregroundStyle(.token(Tokens.Colors.textSecondary))
            }
            .lineLimit(1)
            .truncationMode(.middle)
            .frame(maxWidth: .infinity, alignment: .leading)
            Button("목록에서 빼기", action: forget)
                .buttonStyle(.capsule(.destructive))
        }
    }

    private var profiles: some View {
        FlowRow(spacing: Tokens.Space.grid) {
            chip("기본", selected: profile == nil) { profile = nil }
            ForEach(project.profiles, id: \.self) { name in
                chip(name, selected: profile == name) { profile = name }
            }
        }
    }

    private func chip(_ title: String, selected: Bool, action: @escaping () -> Void) -> some View {
        Button(title, action: action)
            .buttonStyle(.capsule(selected ? .plain : .secondary))
    }
}

struct ProjectKeyRow: View {
    let key: ProjectKey
    let profile: String?

    var body: some View {
        let source = key.source(in: profile)
        FieldRow(key.name, highlighted: key.differs(in: profile)) {
            Text(source?.label ?? "없음")
                .foregroundStyle(.token(source?.unresolved == true ? Tokens.Colors.danger : Tokens.Colors.text))
        } actions: {
            if let expiry = source?.expiry {
                Tag(expiry, tone: (source?.expiresInDays ?? 0) < 0 ? .danger : .warning)
            }
        }
        .help(source?.reference ?? "")
    }
}
#endif
