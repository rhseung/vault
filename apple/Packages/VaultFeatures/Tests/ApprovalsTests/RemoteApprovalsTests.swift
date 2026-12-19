import Foundation
import SwiftUI
import Testing
import VaultKit
import VaultUI

@testable import Approvals

private struct Answer {
    let id: String
    let approve: Bool
    let scope: String
    let duration: String
}

@MainActor
private final class FakeResponder: ApprovalAnswering {
    var waiting: [RemoteApprovalRequest]
    var answers: [Answer] = []

    init(_ waiting: [RemoteApprovalRequest]) {
        self.waiting = waiting
    }

    func requests() -> [RemoteApprovalRequest] {
        waiting
    }

    func answer(_ id: String, approve: Bool, scope: String, duration: String) {
        answers.append(Answer(id: id, approve: approve, scope: scope, duration: duration))
        waiting.removeAll { $0.id == id }
    }
}

private let sample = [
    RemoteApprovalRequest(
        id: "a1",
        kind: "access",
        agent: "claude-code",
        summary: [
            "project": .string("/Users/me/dev/folio"),
            "secrets": .array([.string("OPENAI_API_KEY")]),
            "mode": .string("exec"),
            "command": .string("pnpm dev"),
        ],
        at: Date(timeIntervalSince1970: 1),
        mac: "mac-1"
    ),
    RemoteApprovalRequest(
        id: "b2",
        kind: "secret",
        agent: "codex",
        summary: ["name": .string("SENTRY_DSN")],
        at: Date(timeIntervalSince1970: 2),
        mac: "mac-1"
    ),
]

@MainActor
@Test func showsRequestsThatCanBeAnsweredAwayFromTheMac() async throws {
    let fake = FakeResponder(sample)
    let model = RemoteApprovalsModel(responder: fake)
    await model.refresh()
    #expect(model.requests.map(\.id) == ["a1"])
    #expect(model.requests.first?.title == "OPENAI_API_KEY를 쓰려고 합니다")
    await model.approve(try #require(model.requests.first), scope: .hours8)
    #expect(fake.answers.first?.id == "a1")
    #expect(fake.answers.first?.scope == "grant")
    #expect(fake.answers.first?.duration == "8h")
    #expect(model.requests.isEmpty)
}

#if os(macOS)
@MainActor
@Test func writesRemoteApprovalSnapshots() async throws {
    guard let directory = ProcessInfo.processInfo.environment["VAULTUI_SNAPSHOTS"] else { return }
    let folder = URL(fileURLWithPath: directory, isDirectory: true)
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    let model = RemoteApprovalsModel(responder: FakeResponder(sample))
    await model.refresh()
    for scheme in [ColorScheme.light, .dark] {
        let name = scheme == .dark ? "dark" : "light"
        let appearance: NSAppearance.Name = scheme == .dark ? .darkAqua : .aqua
        var data: Data?
        NSAppearance(named: appearance)?
            .performAsCurrentDrawingAppearance {
                let view = RemoteApprovalList(model: model)
                    .padding(24)
                    .frame(width: 393)
                    .background(.token(Tokens.Colors.background))
                    .environment(\.colorScheme, scheme)
                let renderer = ImageRenderer(content: view)
                renderer.scale = 2
                data = renderer.nsImage?.tiffRepresentation
                    .flatMap(NSBitmapImageRep.init(data:))?
                    .representation(using: .png, properties: [:])
            }
        let png = try #require(data)
        try png.write(to: folder.appendingPathComponent("ios-approval-\(name).png"))
    }
}
#endif
