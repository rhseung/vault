#if os(macOS)
import Foundation
import Observation
import VaultKit

public struct ActivityEntry: Identifiable, Equatable, Sendable {
    public let id: Int
    public let at: Date
    public let agent: String?
    public let op: String
    public let outcome: String
    public let detail: JSONValue

    init(index: Int, _ value: JSONValue) {
        id = index
        at = Date(timeIntervalSince1970: (value["at_ms"]?.number ?? 0) / 1000)
        agent = value["agent"]?.string
        op = value["op"]?.string ?? ""
        outcome = value["outcome"]?.string ?? ""
        detail = value["detail"] ?? .null
    }

    // 값은 기록에 없다. 시크릿 이름이나 항목 제목만 보인다.
    var subject: String {
        let names = detail["secrets"]?.strings ?? []
        if !names.isEmpty { return names.joined(separator: ", ") }
        return detail["name"]?.string ?? detail["title"]?.string ?? detail["ref"]?.string ?? detail["id"]?.string ?? ""
    }
}

public struct ActiveGrant: Identifiable, Equatable, Sendable {
    public let id: String
    public let agent: String
    public let project: String
    public let secrets: [String]
    public let expires: Date?

    init?(_ value: JSONValue) {
        guard let id = value["id"]?.string else { return nil }
        self.id = id
        agent = value["agent"]?.string ?? ""
        project = URL(fileURLWithPath: value["project"]?.string ?? "").lastPathComponent
        secrets = value["secrets"]?.strings ?? []
        expires = value["expires_ms"]?.number.map { Date(timeIntervalSince1970: $0 / 1000) }
    }
}

struct ActivityDay: Identifiable {
    let id: Date
    let entries: [ActivityEntry]
}

@MainActor
@Observable
public final class ActivityModel {
    public private(set) var entries: [ActivityEntry] = []
    public private(set) var grants: [ActiveGrant] = []
    public private(set) var unavailable = false
    private let client: DaemonClient

    public init(client: DaemonClient = DaemonClient()) {
        self.client = client
    }

    init(entries: [ActivityEntry], grants: [ActiveGrant]) {
        client = DaemonClient(socketPath: "")
        self.entries = entries
        self.grants = grants
    }

    public func refresh() {
        do {
            let audit = try client.call("daemon.audit", input: .object(["limit": .number(500)]))
            let listed = audit["entries"]?.array ?? []
            entries = listed.enumerated().map { ActivityEntry(index: $0.offset, $0.element) }.reversed()
            grants = (try client.call("daemon.grant.list")["grants"]?.array ?? []).compactMap(ActiveGrant.init)
            unavailable = false
        } catch {
            unavailable = true
        }
    }

    func revoke(_ grant: ActiveGrant) {
        _ = try? client.call("daemon.grant.revoke", input: .object(["id": .string(grant.id)]))
        refresh()
    }

    var days: [ActivityDay] {
        let calendar = Calendar.current
        let grouped = Dictionary(grouping: entries) { calendar.startOfDay(for: $0.at) }
        return grouped.keys.sorted(by: >).map { ActivityDay(id: $0, entries: grouped[$0] ?? []) }
    }
}
#endif
