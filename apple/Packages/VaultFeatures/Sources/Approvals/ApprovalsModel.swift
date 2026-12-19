#if os(macOS)
import Foundation
import Observation
import VaultKit
import VaultUI

public enum ApprovalScope: String, CaseIterable, Sendable {
    case once, hours8, days30

    var title: String {
        switch self {
        case .once: "이번만"
        case .hours8: "8시간"
        case .days30: "30일"
        }
    }

    var input: [String: JSONValue] {
        switch self {
        case .once: ["scope": .string("once")]
        case .hours8: ["scope": .string("grant"), "for": .string("8h")]
        case .days30: ["scope": .string("grant"), "for": .string("30d")]
        }
    }
}

// 데몬에 쌓인 승인 요청을 떠 있는 패널로 띄운다. 허용은 Touch ID를 거친다.
@MainActor
@Observable
public final class ApprovalsModel {
    public private(set) var requests: [ApprovalRequest] = []
    private let client: DaemonClient
    private let confirm: @MainActor (String) async -> Bool
    private var presented: Set<String> = []

    public init(client: DaemonClient = DaemonClient(), confirm: @escaping @MainActor (String) async -> Bool = Authenticator.confirm) {
        self.client = client
        self.confirm = confirm
    }

    public func watch() async {
        while !Task.isCancelled {
            refresh()
            try? await Task.sleep(for: .seconds(2))
        }
    }

    public func refresh() {
        guard let listed = try? client.call("daemon.requests") else { return }
        requests = (listed["requests"]?.array ?? []).compactMap(ApprovalRequest.init)
        let ids = Set(requests.map(\.id))
        for id in presented.subtracting(ids) {
            PanelStack.shared.dismiss(id: id)
        }
        for request in requests where !presented.contains(request.id) {
            PanelStack.shared.present(id: request.id) { ApprovalPanel(request: request, model: self) }
        }
        presented = ids
    }

    func approve(_ request: ApprovalRequest, scope: ApprovalScope) async {
        guard await confirm(request.title) else { return }
        var input = scope.input
        input["id"] = .string(request.id)
        input["approve"] = .bool(true)
        _ = try? client.call("daemon.decide", input: .object(input))
        refresh()
    }

    func deny(_ request: ApprovalRequest) {
        _ = try? client.call("daemon.decide", input: .object(["id": .string(request.id), "approve": .bool(false)]))
        refresh()
    }

    // 에이전트가 요청한 시크릿은 사람이 패널에만 입력한다. API 토큰 항목으로 저장한 뒤 요청을 닫는다.
    func save(_ request: ApprovalRequest, value: String) async {
        guard !value.isEmpty, await confirm(request.title) else { return }
        let name = request.summary["name"]?.string ?? "secret"
        let input = JSONValue.object([
            "type": .string("api-token"),
            "title": .string(name),
            "fields": .object(["token": .string(value)]),
        ])
        guard (try? client.call("item.create", input: input)) != nil else { return }
        _ = try? client.call("daemon.decide", input: .object(["id": .string(request.id), "approve": .bool(true)]))
        refresh()
    }
}
#endif
