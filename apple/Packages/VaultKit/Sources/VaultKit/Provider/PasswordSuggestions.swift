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

public enum PasswordStyle: Equatable, Sendable {
    case random(length: Int, digits: Bool, symbols: Bool, avoidAmbiguous: Bool)
    case words(Int)
    case pin(Int)
}

extension PasswordSuggestions {
    public static func generate(_ style: PasswordStyle) throws -> String {
        let core: GeneratorStyle =
            switch style {
            case .random(let length, let digits, let symbols, let avoidAmbiguous):
                .random(length: UInt32(clamping: length), digits: digits, symbols: symbols, avoidAmbiguous: avoidAmbiguous)
            case .words(let count): .words(count: UInt32(clamping: count))
            case .pin(let length): .pin(length: UInt32(clamping: length))
            }
        return try generatePassword(style: core)
    }
}
