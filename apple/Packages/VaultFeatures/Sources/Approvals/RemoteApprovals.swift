import Foundation
import Observation
import SwiftUI
import VaultKit
import VaultUI

@MainActor
public protocol ApprovalAnswering {
    func requests() async throws -> [RemoteApprovalRequest]
    func answer(_ id: String, approve: Bool, scope: String, duration: String) async throws
}

extension ApprovalResponder: ApprovalAnswering {}

extension ApprovalRequest {
    init?(remote: RemoteApprovalRequest) {
        var object = remote.summary
        object["id"] = .string(remote.id)
        object["kind"] = .string(remote.kind)
        object["at_ms"] = .number(remote.at.timeIntervalSince1970 * 1000)
        if let agent = remote.agent { object["agent"] = .string(agent) }
        self.init(.object(object))
    }
}

// 맥 앞에 없을 때 올라온 에이전트 승인 요청. 아이폰은 금고를 연 상태에서만 열어 보고 답한다.
@MainActor
@Observable
public final class RemoteApprovalsModel {
    public private(set) var requests: [ApprovalRequest] = []
    public private(set) var macs: [String: String] = [:]
    private let responder: ApprovalAnswering

    public init(responder: ApprovalAnswering) {
        self.responder = responder
    }

    public func refresh() async {
        let remote = (try? await responder.requests()) ?? []
        // 맥에서 시크릿 값을 넣어 달라는 요청은 값을 맥으로 보낼 경로가 없어 맥에서만 받는다.
        let answerable = remote.filter { $0.kind != "secret" }
        requests = answerable.compactMap(ApprovalRequest.init(remote:))
        macs = Dictionary(answerable.map { ($0.id, $0.mac) }) { first, _ in first }
    }

    public func approve(_ request: ApprovalRequest, scope: ApprovalScope) async {
        let remote = scope.remote
        try? await responder.answer(request.id, approve: true, scope: remote.scope, duration: remote.duration)
        await refresh()
    }

    public func deny(_ request: ApprovalRequest) async {
        try? await responder.answer(request.id, approve: false, scope: "once", duration: "")
        await refresh()
    }
}

public struct RemoteApprovalList: View {
    private let model: RemoteApprovalsModel

    public init(model: RemoteApprovalsModel) {
        self.model = model
    }

    public var body: some View {
        VStack(spacing: Tokens.Space.sectionGap) {
            ForEach(model.requests) { request in
                RemoteApprovalPanel(request: request, model: model)
            }
        }
    }
}

struct RemoteApprovalPanel: View {
    let request: ApprovalRequest
    let model: RemoteApprovalsModel?
    @State private var scope = ApprovalScope.once

    var body: some View {
        PanelCard(
            request.title,
            subtitle: request.agent,
            primary: PanelAction("허용") { Task { await model?.approve(request, scope: scope) } },
            secondary: PanelAction("거절") { Task { await model?.deny(request) } }
        ) {
            FieldGroup {
                ForEach(request.rows, id: \.self) { row in
                    FieldRow(row.label) { Text(row.value) }
                }
                if request.kind == .access || request.kind == .grant {
                    FieldRow("기간") { ScopeBar(selection: $scope) }
                }
            }
        }
    }
}
