import Foundation
import VaultKit

public struct ItemSummary: Decodable, Identifiable, Equatable, Sendable {
    public let id: String
    public let type: String
    public let title: String
    public let subtitle: String?
    public let tags: [String]
    public let favorite: Bool
    public var color: String?
    public let site: String?
    public let icon: String?
    public let twoFactor: Bool
    public let atRisk: Bool
    public let trashedMs: UInt64?
    public var archivedMs: UInt64?
    public var updatedMs: UInt64?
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
        public var urlMatch: String?
        public var autosubmit: Bool?
        public var reauth: Bool?

        // 이름, 주소, env 묶음, 복구 코드, 패스키, 파일은 값이 구조라 편집 화면에서 줄 하나로 고치지 않는다.
        public var isStructured: Bool {
            ["name", "address", "key-value", "recovery-codes", "passkey", "file"].contains(kind)
        }

        public var text: String {
            display.isEmpty ? value ?? "" : display.joined(separator: ", ")
        }

        var shown: String {
            id == "security" ? WiFiSecurity(rawValue: text)?.title ?? text : text
        }
    }

    public let id: String
    public let type: String
    public let title: String
    public var color: String?
    public let site: String?
    public let icon: String?
    public let tags: [String]
    public let trashedMs: UInt64?
    public var archivedMs: UInt64?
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

    // 새 항목 메뉴도 이 순서다. 종류 하나만 고르게 하는 곳은 맨 앞 타입으로 만든다.
    public var types: [String] {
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
    case archive
    case trash
}

public enum ItemSort: String, CaseIterable, Sendable {
    case title
    case updated

    var title: String {
        switch self {
        case .title: "이름"
        case .updated: "최근 수정"
        }
    }
}

public struct HealthReport: Decodable, Equatable, Sendable {
    // 선언 순서가 심한 순서다. 한 항목에 문제가 여럿이면 앞의 것을 보인다.
    public enum Problem: String, Decodable, CaseIterable, Sendable {
        case breached
        case siteBreach = "site-breach"
        case reused
        case weak
        case insecure
        case expired
        case recoveryCodes = "recovery-codes"
        case expiring
        case duplicate
        case twoFactor = "two-factor"
        case passkey
    }

    public struct Issue: Decodable, Equatable, Sendable {
        public let item: String
        public let title: String
        public let type: String
        public let problem: Problem
        public let field: String?
        public let detail: String?
    }

    public struct Finding: Identifiable, Equatable, Sendable {
        public let issue: Issue
        public var id: String { issue.item }
    }

    public let issues: [Issue]
    public let breachPrefixes: [String]

    public static let empty = HealthReport(issues: [], breachPrefixes: [])

    public init(issues: [Issue], breachPrefixes: [String]) {
        self.issues = issues
        self.breachPrefixes = breachPrefixes
    }

    private enum CodingKeys: String, CodingKey { case issues, breachPrefixes }

    public var items: Set<String> { Set(issues.map(\.item)) }

    public func count(_ problem: Problem) -> Int {
        Set(issues.filter { $0.problem == problem }.map(\.item)).count
    }

    public var findings: [Finding] {
        let order = Dictionary(uniqueKeysWithValues: Problem.allCases.enumerated().map { ($1, $0) })
        var worst: [String: Issue] = [:]
        for issue in issues {
            if let current = worst[issue.item], order[current.problem, default: 0] <= order[issue.problem, default: 0] { continue }
            worst[issue.item] = issue
        }
        return worst.values
            .sorted {
                let left = order[$0.problem, default: 0]
                let right = order[$1.problem, default: 0]
                return left == right ? $0.title.localizedStandardCompare($1.title) == .orderedAscending : left < right
            }
            .map(Finding.init)
    }
}

struct OneTimeCode: Decodable, Equatable {
    let code: String
    let remainingSeconds: Double
    let period: Double
}

struct RecoveryCode: Decodable, Equatable {
    let code: String
    let used: Bool

    init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        code = try container.decode(String.self, forKey: .code)
        used = try container.decodeIfPresent(Bool.self, forKey: .used) ?? false
    }

    private enum CodingKeys: String, CodingKey { case code, used }
}

public struct VaultChoice: Identifiable, Equatable, Sendable {
    public let id: String
    public let name: String

    public init(id: String, name: String) {
        self.id = id
        self.name = name
    }
}

public struct VaultBinding {
    public let engine: VaultEngine
    public let record: @MainActor ([Data]) -> Void
    public let files: (any VaultFiles)?

    public init(engine: VaultEngine, files: (any VaultFiles)? = nil, record: @escaping @MainActor ([Data]) -> Void) {
        self.engine = engine
        self.files = files
        self.record = record
    }
}
