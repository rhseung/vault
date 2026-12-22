import CloudKit
import Foundation
import VaultCore

public struct RemoteApprovalRequest: Sendable, Equatable, Identifiable {
    public let id: String
    public let kind: String
    public let agent: String?
    public let summary: [String: JSONValue]
    public let at: Date
    public let mac: String

    public init(id: String, kind: String, agent: String?, summary: [String: JSONValue], at: Date, mac: String) {
        self.id = id
        self.kind = kind
        self.agent = agent
        self.summary = summary
        self.at = at
        self.mac = mac
    }
}

public struct StoredApproval: Sendable, Equatable {
    public let id: String
    public let sealed: Data
    public let answer: Data?
}

public protocol ApprovalCloud: Sendable {
    func upload(id: String, sealed: Data) async throws
    func stored() async throws -> [StoredApproval]
    func answer(id: String, with answer: Data) async throws
    func remove(ids: [String]) async throws
}

public enum RemoteApprovalError: Error, Equatable {
    case malformed
}

// 맥 쪽: 데몬의 대기 요청을 봉인해 CloudKit에 올리고, 아이폰·워치가 단 답을 데몬에 넘긴다.
// 서명 확인은 데몬이 한다. 이 중계는 답을 믿지 않는다.
#if os(macOS)
@MainActor
public final class ApprovalRelay {
    private let daemon: DaemonCalling
    private let cloud: ApprovalCloud
    private let seal: (String) throws -> Data
    private let delay: TimeInterval
    private let now: () -> Date
    private var uploaded: Set<String> = []

    // 맥 앞에 있으면 맥에서 먼저 답하도록, 이만큼 답이 없을 때만 휴대폰으로 보낸다.
    public init(
        daemon: DaemonCalling,
        cloud: ApprovalCloud,
        seal: @escaping (String) throws -> Data,
        delay: TimeInterval = 15,
        now: @escaping () -> Date = Date.init
    ) {
        self.daemon = daemon
        self.cloud = cloud
        self.seal = seal
        self.delay = delay
        self.now = now
    }

    public func sync() async throws {
        let listed = try await daemon.call("daemon.remote-records", input: .object([:]))
        let records = listed["records"]?.array ?? []
        var waiting: Set<String> = []
        for record in records {
            guard let id = record["id"]?.string else { continue }
            waiting.insert(id)
            let asked = Date(timeIntervalSince1970: (record["at_ms"]?.number ?? 0) / 1000)
            guard !uploaded.contains(id), now().timeIntervalSince(asked) >= delay else { continue }
            let json = String(bytes: try JSONEncoder().encode(record), encoding: .utf8) ?? ""
            try await cloud.upload(id: id, sealed: try seal(json))
            uploaded.insert(id)
        }

        var finished: [String] = []
        for stored in try await cloud.stored() {
            if let answer = stored.answer {
                let decoded = try JSONDecoder().decode(JSONValue.self, from: answer)
                _ = try? await daemon.call("daemon.decide-remote", input: .object(["answer": decoded]))
                finished.append(stored.id)
            } else if !waiting.contains(stored.id) {
                // 맥에서 먼저 답했거나 만료된 요청은 휴대폰에서 지운다.
                finished.append(stored.id)
            }
        }
        if !finished.isEmpty {
            try await cloud.remove(ids: finished)
            uploaded.subtract(finished)
        }
    }
}
#endif

// 아이폰·워치 쪽: 봉인된 요청을 열어 보여 주고, 기기 서명 키로 서명한 답을 같은 레코드에 쓴다.
@MainActor
public final class ApprovalResponder {
    private let cloud: ApprovalCloud
    private let open: (String, Data) throws -> String
    private let device: String
    private let signingKey: () throws -> Data
    private let now: () -> Date

    public init(
        cloud: ApprovalCloud,
        open: @escaping (String, Data) throws -> String,
        device: String,
        signingKey: @escaping () throws -> Data,
        now: @escaping () -> Date = Date.init
    ) {
        self.cloud = cloud
        self.open = open
        self.device = device
        self.signingKey = signingKey
        self.now = now
    }

    public func requests() async throws -> [RemoteApprovalRequest] {
        try await cloud.stored().filter { $0.answer == nil }.compactMap { stored in
            guard let json = try? open(stored.id, stored.sealed),
                let value = try? JSONDecoder().decode(JSONValue.self, from: Data(json.utf8)),
                let kind = value["kind"]?.string,
                case .object(let summary) = value["summary"] ?? .null
            else { return nil }
            return RemoteApprovalRequest(
                id: stored.id,
                kind: kind,
                agent: value["agent"]?.string,
                summary: summary,
                at: Date(timeIntervalSince1970: (value["at_ms"]?.number ?? 0) / 1000),
                mac: value["mac"]?.string ?? ""
            )
        }.sorted { $0.at > $1.at }
    }

    public func answer(_ id: String, approve: Bool, scope: String = "once", duration: String = "") async throws {
        let decided = UInt64(max(0, now().timeIntervalSince1970 * 1000))
        let json = try signApproval(
            secret: try signingKey(),
            id: id,
            approve: approve,
            scope: scope,
            duration: duration,
            device: device,
            decidedMs: decided
        )
        try await cloud.answer(id: id, with: Data(json.utf8))
    }
}

// CloudKit 개인 DB의 금고 존에 Approval 레코드로 둔다. 레코드 이름은 "approval-<id>".
public struct CloudKitApprovals: ApprovalCloud {
    private static let prefix = "approval-"
    private let database: CKDatabase
    private let zone: CKRecordZone.ID

    public init(database: CKDatabase = CKContainer(identifier: CloudKitSchema.container).privateCloudDatabase, vault: String) {
        self.database = database
        zone = CKRecordZone.ID(zoneName: CloudKitSchema.zoneName(vault: vault))
    }

    private func recordID(_ id: String) -> CKRecord.ID {
        CKRecord.ID(recordName: Self.prefix + id, zoneID: zone)
    }

    public func upload(id: String, sealed: Data) async throws {
        let record = CKRecord(recordType: CloudKitSchema.RecordType.approval.rawValue, recordID: recordID(id))
        record["layout"] = 1 as Int64
        record["sealed"] = sealed
        _ = try await database.modifyRecords(saving: [record], deleting: [], savePolicy: .allKeys)
    }

    public func stored() async throws -> [StoredApproval] {
        let query = CKQuery(recordType: CloudKitSchema.RecordType.approval.rawValue, predicate: NSPredicate(value: true))
        let (results, _) = try await database.records(matching: query, inZoneWith: zone)
        return results.compactMap { _, result in
            guard let record = try? result.get(), let sealed = record["sealed"] as? Data else { return nil }
            let name = record.recordID.recordName
            guard name.hasPrefix(Self.prefix) else { return nil }
            return StoredApproval(id: String(name.dropFirst(Self.prefix.count)), sealed: sealed, answer: record["answer"] as? Data)
        }
    }

    public func answer(id: String, with answer: Data) async throws {
        let record = try await database.record(for: recordID(id))
        record["answer"] = answer
        _ = try await database.modifyRecords(saving: [record], deleting: [], savePolicy: .changedKeys)
    }

    public func remove(ids: [String]) async throws {
        _ = try await database.modifyRecords(saving: [], deleting: ids.map(recordID))
    }
}
