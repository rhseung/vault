#if !os(watchOS)
import CloudKit
import CoreTransferable
import SwiftUI
import VaultKit
import VaultUI

// 가족·팀 금고 목록과 구성원. 금고 키는 두 사람이 안전 번호를 맞춰 본 뒤에만 주고받는다.
public struct SharingView: View {
    private let model: SharedVaults?
    private let preview: [SharedVaults.Vault]
    private let staticRendering: Bool
    @State private var creating = false
    @State private var newName = ""
    @State private var invite: VaultInvite?
    @State private var checking: Check?
    @State private var removing: Removal?
    @State private var problem: String?

    public init(model: SharedVaults) {
        self.model = model
        preview = []
        staticRendering = false
    }

    // 스냅숏용. ImageRenderer가 그리지 못하는 스크롤과 공유 버튼을 평범한 뷰로 바꾼다.
    public init(preview: [SharedVaults.Vault]) {
        model = nil
        self.preview = preview
        staticRendering = true
    }

    private var vaults: [SharedVaults.Vault] { model?.vaults ?? preview }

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
            guard let model else { return }
            await model.discover()
        }
        .alert("새 공유 금고", isPresented: $creating) {
            TextField("이름", text: $newName)
            Button("취소", role: .cancel) { newName = "" }
            Button("만들기") { create() }
        }
        .sheet(item: $checking) { check in
            SafetyNumberSheet(number: check.number, confirm: check.confirmTitle) {
                checking = nil
                confirm(check)
            } cancel: {
                checking = nil
            }
        }
        .confirmationDialog(
            removing.map { "\($0.member.fingerprint) 내보내기" } ?? "",
            isPresented: Binding(get: { removing != nil }, set: { if !$0 { removing = nil } })
        ) {
            Button("내보내고 금고 키 바꾸기", role: .destructive) {
                if let removing { remove(removing) }
                removing = nil
            }
        }
    }

    private var content: some View {
        VStack(alignment: .leading, spacing: Tokens.Space.sectionGap) {
            HStack {
                Text("공유 금고")
                    .tokenFont(Tokens.Fonts.title)
                    .foregroundStyle(.token(Tokens.Colors.text))
                Spacer()
                Button("새 공유 금고") { creating = true }
                    .buttonStyle(.capsule(.primary))
            }
            if let problem = problem ?? model?.failure {
                Text(problem)
                    .tokenFont(Tokens.Fonts.secondary)
                    .foregroundStyle(.token(Tokens.Colors.warning))
            }
            if vaults.isEmpty {
                FieldGroup {
                    FieldRow("공유 금고") {
                        Text("없음").foregroundStyle(.token(Tokens.Colors.textSecondary))
                    }
                }
            }
            ForEach(vaults) { vault in
                VaultGroup(
                    vault: vault,
                    staticRendering: staticRendering,
                    invite: { inviteTo(vault) },
                    check: { member in check(member, in: vault) },
                    checkOwner: { checkOwner(of: vault) },
                    remove: { member in removing = Removal(vault: vault.id, member: member) },
                    leave: { leave(vault) }
                )
            }
            if let invite {
                ShareLink(item: invite, preview: SharePreview(invite.name)) {
                    Text("\(invite.name) 초대 링크 보내기")
                }
                .buttonStyle(.capsule(.primary))
            }
            if let model {
                EmergencyView(model: model.emergency)
                if !model.links.links.isEmpty {
                    LinksGroup(links: model.links)
                }
            }
        }
        .padding(Tokens.Space.sectionGap)
    }

    private func create() {
        let name = newName.trimmingCharacters(in: .whitespacesAndNewlines)
        newName = ""
        guard let model, !name.isEmpty else { return }
        run {
            let share = try await model.create(name: name)
            invite = VaultInvite(name: name, share: share, container: CKContainer(identifier: CloudKitSchema.container))
        }
    }

    private func inviteTo(_ vault: SharedVaults.Vault) {
        guard let model else { return }
        run {
            let share = try await model.share(of: vault.id)
            invite = VaultInvite(name: vault.name, share: share, container: CKContainer(identifier: CloudKitSchema.container))
        }
    }

    private func check(_ member: SharedVaults.Member, in vault: SharedVaults.Vault) {
        guard let number = try? model?.safetyNumber(with: member.keys) else { return }
        checking = Check(vault: vault.id, member: member, number: number)
    }

    private func checkOwner(of vault: SharedVaults.Vault) {
        guard let keys = vault.pendingKey, let number = try? model?.safetyNumber(with: keys) else { return }
        checking = Check(vault: vault.id, member: nil, number: number)
    }

    private func confirm(_ check: Check) {
        guard let model else { return }
        run {
            if let member = check.member {
                try await model.grant(member, in: check.vault)
            } else {
                try await model.acceptKey(in: check.vault)
            }
        }
    }

    private func remove(_ removal: Removal) {
        guard let model else { return }
        run { try await model.remove(removal.member, from: removal.vault) }
    }

    private func leave(_ vault: SharedVaults.Vault) {
        guard let model else { return }
        run { try await model.leave(vault.id) }
    }

    private func run(_ work: @escaping @MainActor () async throws -> Void) {
        Task {
            do {
                try await work()
                problem = nil
            } catch {
                problem = "공유 금고를 바꾸지 못함"
            }
        }
    }

    private struct Check: Identifiable {
        let vault: String
        let member: SharedVaults.Member?
        let number: String

        var id: String { vault + (member?.id ?? "owner") }
        var confirmTitle: String { member == nil ? "같음, 금고 열기" : "같음, 금고 키 보내기" }
    }

    private struct Removal {
        let vault: String
        let member: SharedVaults.Member
    }
}

struct VaultInvite: Transferable {
    let name: String
    let share: CKShare
    let container: CKContainer

    static var transferRepresentation: some TransferRepresentation {
        CKShareTransferRepresentation { invite in
            .existing(invite.share, container: invite.container)
        }
    }
}

struct VaultGroup: View {
    let vault: SharedVaults.Vault
    let staticRendering: Bool
    let invite: () -> Void
    let check: (SharedVaults.Member) -> Void
    let checkOwner: () -> Void
    let remove: (SharedVaults.Member) -> Void
    let leave: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: Tokens.Space.groupGap) {
            FieldGroup(vault.name) {
                if !vault.isOpen, vault.pendingKey != nil {
                    FieldRow("금고 키", text: "받음") {
                        Button("번호 확인", action: checkOwner)
                            .buttonStyle(.capsule(.primary))
                    }
                }
                ForEach(vault.members) { member in
                    MemberRow(
                        member: member,
                        canManage: vault.isOwner,
                        check: { check(member) },
                        remove: { remove(member) }
                    )
                }
            }
            HStack(spacing: Tokens.Space.grid * 2) {
                if vault.isOwner {
                    Button("초대", action: invite)
                        .buttonStyle(.capsule())
                }
                Spacer()
                Button(vault.isOwner ? "금고 지우기" : "나가기", action: leave)
                    .buttonStyle(.capsule(.destructive))
            }
        }
    }
}

struct MemberRow: View {
    let member: SharedVaults.Member
    let canManage: Bool
    let check: () -> Void
    let remove: () -> Void

    private var role: String {
        if member.isMe { return "나" }
        return member.isOwner ? "주인" : "구성원"
    }

    var body: some View {
        FieldRow(role) {
            Text(member.fingerprint)
                .monospacedDigit()
        } actions: {
            if canManage, !member.isMe {
                if member.hasKey {
                    Button("내보내기", action: remove)
                        .buttonStyle(.capsule(.destructive))
                } else {
                    Button("번호 확인", action: check)
                        .buttonStyle(.capsule(.primary))
                }
            }
        }
    }
}

// 두 사람 화면에 같은 60자리가 떠야 한다. 숫자는 SF Pro 고정 폭 숫자로 다섯 자리씩.
struct SafetyNumberSheet: View {
    let number: String
    let confirm: String
    let onConfirm: () -> Void
    let cancel: () -> Void

    init(number: String, confirm: String, onConfirm: @escaping () -> Void, cancel: @escaping () -> Void) {
        self.number = number
        self.confirm = confirm
        self.onConfirm = onConfirm
        self.cancel = cancel
    }

    private var groups: [String] { number.split(separator: " ").map(String.init) }

    var body: some View {
        VStack(alignment: .leading, spacing: Tokens.Space.sectionGap) {
            Text("상대 화면과 같은 번호인지 확인")
                .tokenFont(Tokens.Fonts.title)
                .foregroundStyle(.token(Tokens.Colors.text))
            Grid(horizontalSpacing: Tokens.Space.sectionGap, verticalSpacing: Tokens.Space.grid * 2) {
                ForEach(0..<3, id: \.self) { row in
                    GridRow {
                        ForEach(0..<4, id: \.self) { column in
                            Text(groups.indices.contains(row * 4 + column) ? groups[row * 4 + column] : "")
                                .tokenFont(Tokens.Fonts.number)
                                .monospacedDigit()
                                .foregroundStyle(.token(Tokens.Colors.text))
                        }
                    }
                }
            }
            .padding(Tokens.Space.sectionGap)
            .frame(maxWidth: .infinity)
            .cardSurface()
            HStack(spacing: Tokens.Space.grid * 2) {
                Spacer()
                Button("다름", action: cancel)
                    .buttonStyle(.capsule())
                    .keyboardShortcut(.cancelAction)
                Button(confirm, action: onConfirm)
                    .buttonStyle(.capsule(.primary))
                    .keyboardShortcut(.defaultAction)
            }
        }
        .padding(Tokens.Space.sectionGap)
        .frame(width: 440)
        .background(.token(Tokens.Colors.background))
    }
}
#endif
