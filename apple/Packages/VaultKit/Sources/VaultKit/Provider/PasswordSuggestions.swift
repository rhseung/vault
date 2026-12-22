import VaultCore

public struct SuggestedPassword: Equatable, Sendable {
    public enum Kind: Sendable {
        case strong, alphanumeric, passphrase
    }

    public let kind: Kind
    public let value: String
}

// 가입 폼이 비밀번호를 만들어 달라고 할 때. 금고를 열지 않아도 된다.
public enum PasswordSuggestions {
    public static func make(host: String?, rules: String?, confirmRules: String?, quirks: String?) throws -> [SuggestedPassword] {
        let request = PasswordRequest(host: host, rules: rules, confirmRules: confirmRules, quirks: quirks)
        return try generatePasswords(request: request).map { generated in
            let kind: SuggestedPassword.Kind =
                switch generated.kind {
                case .strong: .strong
                case .alphanumeric: .alphanumeric
                case .passphrase: .passphrase
                }
            return SuggestedPassword(kind: kind, value: generated.value)
        }
    }
}
