import Foundation
import Testing

@testable import VaultKit

private final class FakeCloud: ApprovalCloud, @unchecked Sendable {
    var records: [String: (sealed: Data, answer: Data?)] = [:]

    func upload(id: String, sealed: Data) async throws { records[id] = (sealed, nil) }

    func stored() async throws -> [StoredApproval] {
        records.map { StoredApproval(id: $0.key, sealed: $0.value.sealed, answer: $0.value.answer) }
    }

    func answer(id: String, with answer: Data) async throws { records[id]?.answer = answer }

    func remove(ids: [String]) async throws {
        for id in ids { records[id] = nil }
    }
}

private final class FakeDaemon: DaemonCalling, @unchecked Sendable {
    var pending: [JSONValue] = []
    var decided: [JSONValue] = []

    func call(_ op: String, input: JSONValue) async throws -> JSONValue {
        switch op {
        case "daemon.remote-records": return .object(["records": .array(pending)])
        case "daemon.decide-remote":
            decided.append(input)
            return .object([:])
        default: return .null
        }
    }

    func callApproved(_ op: String, input: JSONValue, timeout: Duration) async throws -> JSONValue {
        try await call(op, input: input)
    }
}

@MainActor
struct RemoteApprovalTests {
    private func record(_ id: String, atMs: Double) -> JSONValue {
        .object([
            "id": .string(id), "kind": .string("op"), "agent": .string("claude-code"),
            "summary": .object(["op": .string("item.create")]), "at_ms": .number(atMs), "mac": .string("mac"),
        ])
    }

    @Test func waitsBeforeAskingThePhoneThenRelaysTheAnswer() async throws {
        let daemon = FakeDaemon()
        let cloud = FakeCloud()
        var clock = Date(timeIntervalSince1970: 100)
        let relay = ApprovalRelay(
            daemon: daemon,
            cloud: cloud,
            seal: { Data($0.utf8) },
            delay: 15,
            now: { clock }
        )
        daemon.pending = [record("abc", atMs: 95_000)]
        try await relay.sync()
        #expect(cloud.records.isEmpty)

        clock = Date(timeIntervalSince1970: 120)
        try await relay.sync()
        #expect(cloud.records["abc"] != nil)

        let responder = ApprovalResponder(
            cloud: cloud,
            open: { _, sealed in String(decoding: sealed, as: UTF8.self) },
            device: "phone",
            signingKey: { Data(repeating: 7, count: 32) },
            now: { clock }
        )
        let requests = try await responder.requests()
        #expect(requests.map(\.id) == ["abc"])
        #expect(requests.first?.agent == "claude-code")
        try await responder.answer("abc", approve: true)
        #expect(try await responder.requests().isEmpty)

        try await relay.sync()
        #expect(daemon.decided.first?["answer"]?["device"] == .string("phone"))
        #expect(daemon.decided.first?["answer"]?["approve"] == .bool(true))
        #expect(cloud.records.isEmpty)
    }

    @Test func removesRequestsAnsweredOnTheMac() async throws {
        let daemon = FakeDaemon()
        let cloud = FakeCloud()
        let relay = ApprovalRelay(daemon: daemon, cloud: cloud, seal: { Data($0.utf8) }, delay: 0)
        daemon.pending = [record("abc", atMs: 0)]
        try await relay.sync()
        #expect(cloud.records.count == 1)
        daemon.pending = []
        try await relay.sync()
        #expect(cloud.records.isEmpty)
        #expect(daemon.decided.isEmpty)
    }
}
