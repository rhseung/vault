import Foundation

// 아이폰이 워치로 보내는 즐겨찾기 묶음. 금고 전체가 아니라 사용자가 즐겨찾기한 것만 담는다.
public struct WatchPayload: Codable, Equatable, Sendable {
    public var codes: [WatchCode]
    public var networks: [WatchNetwork]
    public var values: [WatchValue]
    public var approvals: [WatchApproval]

    public init(
        codes: [WatchCode] = [],
        networks: [WatchNetwork] = [],
        values: [WatchValue] = [],
        approvals: [WatchApproval] = []
    ) {
        self.codes = codes
        self.networks = networks
        self.values = values
        self.approvals = approvals
    }

    public static let empty = Self()

    public var isEmpty: Bool {
        codes.isEmpty && networks.isEmpty && values.isEmpty && approvals.isEmpty
    }

    public func encoded() throws -> Data {
        try JSONEncoder().encode(self)
    }

    public static func decode(_ data: Data) throws -> Self {
        try JSONDecoder().decode(Self.self, from: data)
    }
}

public struct WatchCode: Codable, Equatable, Sendable, Identifiable, CustomStringConvertible, CustomDebugStringConvertible {
    public let id: String
    public let title: String
    public let uri: String

    public init(id: String, title: String, uri: String) {
        self.id = id
        self.title = title
        self.uri = uri
    }

    public var description: String { "WatchCode(\(id))" }
    public var debugDescription: String { description }
}

public struct WatchNetwork: Codable, Equatable, Sendable, Identifiable, CustomStringConvertible, CustomDebugStringConvertible {
    public let id: String
    public let title: String
    public let ssid: String
    public let password: String
    public let security: String
    public let hidden: Bool

    public init(id: String, title: String, ssid: String, password: String, security: String, hidden: Bool) {
        self.id = id
        self.title = title
        self.ssid = ssid
        self.password = password
        self.security = security
        self.hidden = hidden
    }

    public var description: String { "WatchNetwork(\(id))" }
    public var debugDescription: String { description }
}

public struct WatchValue: Codable, Equatable, Sendable, Identifiable, CustomStringConvertible, CustomDebugStringConvertible {
    public let id: String
    public let title: String
    public let label: String
    public let value: String

    public init(id: String, title: String, label: String, value: String) {
        self.id = id
        self.title = title
        self.label = label
        self.value = value
    }

    public var description: String { "WatchValue(\(id))" }
    public var debugDescription: String { description }
}

public struct WatchApproval: Codable, Equatable, Sendable, Identifiable {
    public let id: String
    public let title: String
    public let agent: String?

    public init(id: String, title: String, agent: String?) {
        self.id = id
        self.title = title
        self.agent = agent
    }
}

public struct WatchAnswer: Codable, Equatable, Sendable {
    public let id: String
    public let approve: Bool

    public init(id: String, approve: Bool) {
        self.id = id
        self.approve = approve
    }
}

public enum WatchKeys {
    public static let payload = "payload"
    public static let answer = "answer"
}
