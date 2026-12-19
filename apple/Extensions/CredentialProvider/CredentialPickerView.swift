import SwiftUI
import VaultKit
import VaultUI

struct PickerRow: Identifiable, Equatable {
    enum Kind: Equatable {
        case password
        case passkey(Data)
        case code
    }

    let id: String
    let item: String
    let title: String
    let subtitle: String
    let kind: Kind

    init(password: ProviderIdentities.Password) {
        id = "password-\(password.item)"
        item = password.item
        title = password.user.isEmpty ? password.service : password.user
        subtitle = password.service
        kind = .password
    }

    init(passkey: ProviderIdentities.Passkey) {
        id = "passkey-\(passkey.credentialId)"
        item = passkey.item
        title = passkey.user.isEmpty ? passkey.rpId : passkey.user
        subtitle = passkey.rpId
        kind = .passkey(Data(base64URL: passkey.credentialId) ?? Data())
    }

    init(code: ProviderIdentities.Code) {
        id = "code-\(code.item)"
        item = code.item
        title = code.label
        subtitle = code.service
        kind = .code
    }

    var systemImage: String {
        switch kind {
        case .password: "key.horizontal"
        case .passkey: "person.badge.key"
        case .code: "timer"
        }
    }
}

struct CredentialPickerView: View {
    let rows: [PickerRow]
    let pick: @MainActor (PickerRow) -> Void
    let cancel: @MainActor () -> Void
    @State private var query = ""

    var body: some View {
        VStack(alignment: .leading, spacing: Tokens.Space.sectionGap) {
            HStack(spacing: Tokens.Space.grid * 2) {
                VaultGlyph()
                    .foregroundStyle(.token(Tokens.Colors.accentIcon))
                    .frame(width: 20, height: 20)
                TextField("검색", text: $query)
                    .textFieldStyle(.plain)
                Button("취소", action: cancel)
                    .buttonStyle(.capsule())
                    .keyboardShortcut(.cancelAction)
            }
            if !shown.isEmpty {
                ListSurface {
                    ForEach(shown) { row in
                        Button {
                            pick(row)
                        } label: {
                            ListRow(row.title, subtitle: row.subtitle) {
                                Image(systemName: row.systemImage)
                                    .font(.system(size: 12, weight: .medium))
                                    .foregroundStyle(.token(Tokens.Colors.textSecondary))
                                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                                    .background(.token(Tokens.Colors.fill))
                                    .accessibilityHidden(true)
                            }
                            .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                    }
                }
            }
            Spacer(minLength: 0)
        }
        .padding(Tokens.Space.sectionGap)
        .frame(minWidth: 360, minHeight: 280)
        .background(.token(Tokens.Colors.background))
    }

    private var shown: [PickerRow] {
        let text = query.trimmingCharacters(in: .whitespaces)
        guard !text.isEmpty else { return rows }
        return rows.filter { $0.title.localizedCaseInsensitiveContains(text) || $0.subtitle.localizedCaseInsensitiveContains(text) }
    }
}

struct ProviderConfiguredView: View {
    let done: @MainActor () -> Void

    var body: some View {
        VStack(spacing: Tokens.Space.sectionGap) {
            VaultLogo()
                .frame(width: 64, height: 64)
            Text("Vault로 자동완성")
                .tokenFont(Tokens.Fonts.title)
                .foregroundStyle(.token(Tokens.Colors.text))
            Button("완료", action: done)
                .buttonStyle(.capsule(.primary))
                .keyboardShortcut(.defaultAction)
        }
        .padding(Tokens.Space.sectionGap * 2)
        .frame(minWidth: 360, minHeight: 280)
        .background(.token(Tokens.Colors.background))
    }
}
