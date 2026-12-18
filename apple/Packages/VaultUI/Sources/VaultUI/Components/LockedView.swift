import SwiftUI

public struct LockedView<Alternatives: View>: View {
    @Binding private var password: String
    private let unlock: () -> Void
    private let alternatives: Alternatives

    public init(password: Binding<String>, unlock: @escaping () -> Void, @ViewBuilder alternatives: () -> Alternatives) {
        _password = password
        self.unlock = unlock
        self.alternatives = alternatives()
    }

    public var body: some View {
        VStack(spacing: 18) {
            VaultLogo()
                .frame(width: 64, height: 64)
            Text(verbatim: "Vault")
                .tokenFont(Tokens.Fonts.title)
                .foregroundStyle(.token(Tokens.Colors.text))
            HStack(spacing: 0) {
                SecureField("암호", text: $password)
                    .textFieldStyle(.plain)
                    .tokenFont(Tokens.Fonts.body)
                    .onSubmit(unlock)
                Button(action: unlock) {
                    Image(systemName: "touchid")
                        .foregroundStyle(.token(Tokens.Colors.onAccent))
                        .frame(width: Tokens.Size.control, height: Tokens.Size.control)
                        .background(.token(Tokens.Colors.accent), in: Circle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Touch ID로 열기")
            }
            .padding(.leading, Tokens.Space.rowLeading)
            .padding(.trailing, Tokens.Space.grid)
            .frame(width: 260, height: Tokens.Size.lockField)
            .background(.token(Tokens.Colors.card), in: Capsule())
            .overlay(Capsule().strokeBorder(.token(Tokens.Colors.outline)))
            alternatives
                .buttonStyle(.capsule(.plain))
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(.token(Tokens.Colors.background))
    }
}

extension LockedView where Alternatives == EmptyView {
    public init(password: Binding<String>, unlock: @escaping () -> Void) {
        self.init(password: password, unlock: unlock) { EmptyView() }
    }
}
