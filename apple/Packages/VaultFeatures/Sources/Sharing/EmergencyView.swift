#if !os(watchOS)
import CloudKit
import SwiftUI
import VaultKit
import VaultUI

// 비상 연락인. 내가 둔 연락인과, 나를 연락인으로 둔 사람을 한 화면에 둔다.
struct EmergencyView: View {
    private let model: EmergencyAccess?
    private let previewContacts: [EmergencyAccess.Contact]
    private let previewGrantors: [EmergencyAccess.Grantor]
    private let staticRendering: Bool
    @State private var adding = false
    @State private var code = ""
    @State private var checking: Check?
    @State private var invite: VaultInvite?
    @State private var problem: String?

    init(model: EmergencyAccess) {
        self.model = model
        previewContacts = []
        previewGrantors = []
        staticRendering = false
    }

    init(contacts: [EmergencyAccess.Contact], grantors: [EmergencyAccess.Grantor]) {
        model = nil
        previewContacts = contacts
        previewGrantors = grantors
        staticRendering = true
    }

    private var contacts: [EmergencyAccess.Contact] { model?.contacts ?? previewContacts }
    private var grantors: [EmergencyAccess.Grantor] { model?.grantors ?? previewGrantors }

    var body: some View {
        VStack(alignment: .leading, spacing: Tokens.Space.groupGap) {
            mine
            if let problem {
                Text(problem)
                    .tokenFont(Tokens.Fonts.secondary)
                    .foregroundStyle(.token(Tokens.Colors.warning))
            }
            if !grantors.isEmpty {
                FieldGroup("나를 연락인으로 둔 사람") {
                    ForEach(grantors) { grantor in
                        GrantorRow(grantor: grantor, request: { check(grantor) }, open: { open(grantor) })
                    }
                }
            }
        }
        .alert("비상 연락인 추가", isPresented: $adding) {
            TextField("연락인 코드", text: $code)
            Button("취소", role: .cancel) { code = "" }
            Button("다음") { checkNew() }
        }
        .sheet(item: $checking) { check in
            SafetyNumberSheet(number: check.number, confirm: check.confirmTitle) {
                checking = nil
                confirm(check)
            } cancel: {
                checking = nil
            }
        }
    }

    @ViewBuilder private var mine: some View {
        FieldGroup("비상 연락인") {
            if contacts.isEmpty {
                FieldRow("연락인") {
                    Text("없음").foregroundStyle(.token(Tokens.Colors.textSecondary))
                }
            }
            ForEach(contacts) { contact in
                ContactRow(
                    contact: contact,
                    staticRendering: staticRendering,
                    setWait: { hours in run { try await model?.setWait(hours, for: contact) } },
                    deny: { run { try await model?.deny(contact) } },
                    remove: { run { try await model?.remove(contact) } },
                    invite: { inviteTo(contact) }
                )
            }
        }
        HStack(spacing: Tokens.Space.grid * 2) {
            Button("연락인 추가") { adding = true }
                .buttonStyle(.capsule())
            if let code = try? model?.inviteCode(), !staticRendering {
                ShareLink(item: code) { Text("내 연락인 코드") }
                    .buttonStyle(.capsule())
            } else {
                Button("내 연락인 코드") {}
                    .buttonStyle(.capsule())
            }
            Spacer()
            if let invite, !staticRendering {
                ShareLink(item: invite, preview: SharePreview(invite.name)) { Text("초대 링크 보내기") }
                    .buttonStyle(.capsule(.primary))
            }
        }
    }

    private func checkNew() {
        defer { code = "" }
        guard let model, let identity = try? model.contact(fromInvite: code), let number = try? model.safetyNumber(with: identity.keys)
        else {
            problem = "연락인 코드가 아님"
            return
        }
        checking = Check(target: .newContact(identity), number: number)
    }

    private func check(_ grantor: EmergencyAccess.Grantor) {
        guard let number = try? model?.safetyNumber(with: grantor.keys) else { return }
        checking = Check(target: .grantor(grantor), number: number)
    }

    private func confirm(_ check: Check) {
        guard let model else { return }
        switch check.target {
        case .newContact(let identity):
            run {
                let share = try await model.add(identity, waitHours: 48)
                invite = VaultInvite(name: "비상 연락인", share: share, container: CKContainer(identifier: CloudKitSchema.container))
            }
        case .grantor(let grantor):
            run { try await model.request(grantor) }
        }
    }

    private func inviteTo(_ contact: EmergencyAccess.Contact) {
        guard let model else { return }
        run {
            let share = try await model.share(of: contact)
            invite = VaultInvite(name: "비상 연락인", share: share, container: CKContainer(identifier: CloudKitSchema.container))
        }
    }

    private func open(_ grantor: EmergencyAccess.Grantor) {
        guard let model else { return }
        run { try await model.open(grantor) }
    }

    private func run(_ work: @escaping @MainActor () async throws -> Void) {
        Task {
            do {
                try await work()
                problem = nil
            } catch {
                problem = "비상 연락인을 바꾸지 못함"
            }
        }
    }

    private struct Check: Identifiable {
        enum Target {
            case newContact(MemberIdentity)
            case grantor(EmergencyAccess.Grantor)
        }

        let target: Target
        let number: String

        var id: String { number }
        var confirmTitle: String {
            switch target {
            case .newContact: "같음, 연락인으로 두기"
            case .grantor: "같음, 열람 요청"
            }
        }
    }
}

struct ContactRow: View {
    let contact: EmergencyAccess.Contact
    let staticRendering: Bool
    let setWait: (Int) -> Void
    let deny: () -> Void
    let remove: () -> Void
    let invite: () -> Void

    var body: some View {
        if case .waiting(let releaseAt) = contact.state, !contact.released {
            FieldRow("요청 받음") {
                ReleaseTime(ms: releaseAt)
            } actions: {
                Button("거절", action: deny)
                    .buttonStyle(.capsule(.destructive))
            }
        } else {
            FieldRow(contact.released ? "넘겨줌" : "연락인") {
                Text(contact.fingerprint)
                    .monospacedDigit()
            } actions: {
                if !contact.released {
                    waitMenu
                }
                Button("빼기", action: remove)
                    .buttonStyle(.capsule(.destructive))
            }
        }
    }

    @ViewBuilder private var waitMenu: some View {
        if staticRendering {
            Button(Self.label(contact.waitHours)) {}
                .buttonStyle(.capsule())
        } else {
            Menu(Self.label(contact.waitHours)) {
                ForEach(EmergencyAccess.waitChoices, id: \.self) { hours in
                    Button(Self.label(hours)) { setWait(hours) }
                }
                Divider()
                Button("초대 링크 다시 만들기", action: invite)
            }
            .menuStyle(.button)
            .buttonStyle(.capsule())
            .fixedSize()
        }
    }

    static func label(_ hours: Int) -> String {
        hours % 24 == 0 && hours >= 72 ? "\(hours / 24)일 대기" : "\(hours)시간 대기"
    }
}

struct GrantorRow: View {
    let grantor: EmergencyAccess.Grantor
    let request: () -> Void
    let open: () -> Void

    var body: some View {
        switch grantor.state {
        case .waiting(let releaseAt) where grantor.shareURL == nil:
            FieldRow("열림 예정") { ReleaseTime(ms: releaseAt) }
        case .due where grantor.shareURL == nil:
            FieldRow("주인") {
                Text(grantor.fingerprint).monospacedDigit()
            }
        default:
            FieldRow("주인") {
                Text(grantor.fingerprint).monospacedDigit()
            } actions: {
                if grantor.shareURL != nil {
                    Button("열기", action: open)
                        .buttonStyle(.capsule(.primary))
                } else {
                    Button("열람 요청", action: request)
                        .buttonStyle(.capsule(.primary))
                }
            }
        }
    }
}

struct LinksGroup: View {
    let links: ShareLinks
    @State private var failed = false

    var body: some View {
        FieldGroup("공유 링크") {
            ForEach(links.links) { link in
                FieldRow(link.title) {
                    Text(link.expires, format: .dateTime.month().day().hour().minute())
                        .monospacedDigit()
                } actions: {
                    Button("지우기") {
                        Task {
                            do {
                                try await links.revoke(link)
                                failed = false
                            } catch {
                                failed = true
                            }
                        }
                    }
                    .buttonStyle(.capsule(.destructive))
                }
            }
        }
        if failed {
            Text("링크를 지우지 못함")
                .tokenFont(Tokens.Fonts.secondary)
                .foregroundStyle(.token(Tokens.Colors.warning))
        }
    }
}

private struct ReleaseTime: View {
    let ms: UInt64

    var body: some View {
        Text(Date(timeIntervalSince1970: TimeInterval(ms) / 1000), format: .dateTime.month().day().hour().minute())
            .monospacedDigit()
    }
}
#endif
