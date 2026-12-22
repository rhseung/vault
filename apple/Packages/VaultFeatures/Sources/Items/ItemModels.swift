import Foundation

public struct ItemSummary: Decodable, Identifiable, Equatable, Sendable {
    public let id: String
    public let type: String
    public let title: String
    public let subtitle: String?
    public let tags: [String]
    public let favorite: Bool
    public var color: String?
    public let site: String?
    public let twoFactor: Bool
    public let atRisk: Bool
    public let trashedMs: UInt64?
}

public struct ItemDetail: Decodable, Equatable, Sendable {
    public struct Section: Decodable, Equatable, Sendable {
        public let id: String
        public let label: String
    }

    public struct Field: Decodable, Identifiable, Equatable, Sendable {
        public let id: String
        public let kind: String
        public let label: String
        public let section: String?
        public let concealed: Bool
        public let custom: Bool
        public let value: String?
        public let display: [String]

        // 이름, 주소, env 묶음, 복구 코드, 패스키, 파일은 값이 구조라 편집 화면에서 줄 하나로 고치지 않는다.
        public var isStructured: Bool {
            ["name", "address", "key-value", "recovery-codes", "passkey", "file"].contains(kind)
        }

        public var text: String {
            display.isEmpty ? value ?? "" : display.joined(separator: ", ")
        }
    }

    public let id: String
    public let type: String
    public let title: String
    public var color: String?
    public let site: String?
    public let tags: [String]
    public let trashedMs: UInt64?
    public let sections: [Section]
    public let fields: [Field]

    public var website: String? {
        fields.first { $0.kind == "url" && !$0.text.isEmpty }
            .map { URL(string: $0.text)?.host() ?? $0.text }
    }
}

public enum ItemCategory: String, CaseIterable, Sendable {
    case login, payment, identity, developer, wifi, note

    public var title: String {
        switch self {
        case .login: "로그인"
        case .payment: "결제"
        case .identity: "신분"
        case .developer: "개발"
        case .wifi: "Wi-Fi"
        case .note: "메모"
        }
    }

    public var systemImage: String {
        switch self {
        case .login: "key.horizontal"
        case .payment: "creditcard"
        case .identity: "person.text.rectangle"
        case .developer: "curlybraces"
        case .wifi: "wifi"
        case .note: "doc.text"
        }
    }

    public var types: Set<String> {
        switch self {
        case .login: ["login"]
        case .payment: ["card", "bank-account"]
        case .identity: ["identity", "passport", "drivers-license", "resident-card"]
        case .developer: ["api-token", "ssh-key", "database", "env-bundle", "software-license"]
        case .wifi: ["wifi"]
        case .note: ["secure-note", "blank"]
        }
    }

    public static func of(_ type: String) -> ItemCategory {
        allCases.first { $0.types.contains(type) } ?? .note
    }
}

public enum ItemFilter: Hashable, Sendable {
    case all
    case favorites
    case twoFactor
    case atRisk
    case category(ItemCategory)
    case tag(String)
    case trash
}

struct FieldDraft: Identifiable, Equatable {
    var id: String
    var label: String
    var value: String
    var original: String
    var section: String?
    var concealed: Bool
    var structured = false
    var isNew = false
    var website = false
}

enum NewFieldKind {
    case text, concealed, website
}

struct ItemDraft: Equatable {
    var title: String
    var fields: [FieldDraft]
    var removed: [String] = []
}
