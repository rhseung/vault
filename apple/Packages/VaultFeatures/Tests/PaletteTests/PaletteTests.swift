#if os(macOS)
import Foundation
import Testing
import VaultKit

@testable import Palette

typealias SnapshotDaemon = FakeDaemon

final class FakeDaemon: DaemonCalling, @unchecked Sendable {
    var asked: [(String, JSONValue)] = []

    func call(_ op: String, input: JSONValue) throws -> JSONValue {
        asked.append((op, input))
        switch op {
        case "item.list" where input["query"] != nil:
            return .object([
                "items": .array([
                    .object([
                        "id": .string("i1"), "type": .string("login"), "title": .string("Slack"),
                        "subtitle": .string("test@example.com"), "two_factor": .bool(true),
                    ]),
                    .object([
                        "id": .string("i3"), "type": .string("login"), "title": .string("Slack"),
                        "subtitle": .string("hyeon@example.com"),
                    ]),
                ])
            ])
        case "item.list":
            return .object([
                "items": .array([
                    .object([
                        "id": .string("i1"), "type": .string("login"), "title": .string("Slack"),
                        "subtitle": .string("test@example.com"), "two_factor": .bool(true),
                    ]),
                    .object(["id": .string("i2"), "type": .string("card"), "title": .string("카드"), "subtitle": .string("")]),
                ])
            ])
        case "item.get":
            return .object([
                "type": .string("card"),
                "fields": .array([
                    .object(["id": .string("holder"), "label": .string("이름"), "concealed": .bool(false), "value": .string("Test User")]),
                    .object(["id": .string("number"), "label": .string("카드 번호"), "concealed": .bool(true)]),
                    .object(["id": .string("notes"), "label": .string("메모"), "concealed": .bool(false), "value": .string("")]),
                ]),
            ])
        default:
            return .null
        }
    }

    func callApproved(_ op: String, input: JSONValue, timeout: Duration) throws -> JSONValue {
        try call(op, input: input)
    }
}

@MainActor
@Test func theSelectedRowStaysVisible() {
    let rows = (0..<20).map { PaletteRow(item: "\($0)", type: "login", title: "항목", subtitle: "", kind: .item) }
    for selected in rows.indices {
        let visible = PaletteView.visible(rows, selected: selected)
        #expect(visible.count == 7)
        #expect(visible.contains(rows[selected]))
    }
    #expect(PaletteView.visible(Array(rows.prefix(3)), selected: 2).count == 3)
}

@MainActor
private func settle() async {
    for _ in 0..<5 { await Task.yield() }
}

@Test @MainActor func searchesAndOffersCodesBesideLogins() async {
    var chosen: [PaletteChoice] = []
    let model = PaletteModel(daemon: FakeDaemon()) { chosen.append($0) }
    model.reset()
    await settle()
    #expect(model.rows.map(\.title) == ["Slack", "Slack 인증 코드", "카드"])
    model.press(.enter)
    #expect(chosen.last == .fill(item: "i1", fill: ["fill": .string("login")]))
    model.press(.copy)
    #expect(chosen.last == .copy(item: "i1", fill: ["fill": .string("password")]))
    model.press(.down)
    model.press(.enter)
    #expect(chosen.last == .fill(item: "i1", fill: ["fill": .string("one-time-code")]))
}

@Test @MainActor func opensOtherItemsToPickAField() async {
    var chosen: [PaletteChoice] = []
    let model = PaletteModel(daemon: FakeDaemon()) { chosen.append($0) }
    model.reset()
    await settle()
    model.selected = 2
    model.press(.enter)
    await settle()
    #expect(model.opened?.title == "카드")
    #expect(model.rows.map(\.title) == ["이름", "카드 번호"])
    model.press(.down)
    model.press(.large)
    #expect(chosen.last == .show(item: "i2", fill: ["fill": .string("field"), "field": .string("number")], label: "카드 번호"))
    model.press(.left)
    await settle()
    #expect(model.opened == nil)
    #expect(model.rows.count == 3)
}

private final class LockedDaemon: DaemonCalling, @unchecked Sendable {
    var locked = true
    var declines = false
    var asked: [String] = []

    func call(_ op: String, input: JSONValue) throws -> JSONValue {
        asked.append(op)
        switch op {
        case "daemon.status":
            return .object(["locked": .bool(locked), "unlock_declined": .bool(declines)])
        case "daemon.unlock":
            guard declines else {
                locked = false
                return .null
            }
            throw DaemonError.failed(code: "locked", message: "")
        default:
            if locked { throw DaemonError.failed(code: "locked", message: "") }
            return try FakeDaemon().call(op, input: input)
        }
    }

    func callApproved(_ op: String, input: JSONValue, timeout: Duration) throws -> JSONValue {
        try call(op, input: input)
    }
}

@Test @MainActor func aLockedVaultUnlocksFromThePalette() async {
    let daemon = LockedDaemon()
    var opened = 0
    let unlocked = await withCheckedContinuation { continuation in
        let model = PaletteModel(
            daemon: daemon,
            unlockStep: .milliseconds(1),
            openApp: { opened += 1 },
            settled: { continuation.resume(returning: $0) },
            choose: { _ in }
        )
        Task { @MainActor in
            model.reset()
            await settle()
            #expect(model.gate == .locked)
            #expect(model.rows.isEmpty)
            #expect(!model.press(.down))
            model.press(.enter)
            #expect(model.gate == .unlocking)
        }
    }
    #expect(unlocked)
    #expect(opened == 1)
    #expect(daemon.asked.contains("daemon.unlock"))
}

@Test @MainActor func aDeclinedTouchIDStopsWaiting() async {
    let daemon = LockedDaemon()
    daemon.declines = true
    let unlocked = await withCheckedContinuation { continuation in
        let model = PaletteModel(daemon: daemon, settled: { continuation.resume(returning: $0) }, choose: { _ in })
        Task { @MainActor in
            model.reset()
            await settle()
            model.unlock()
        }
    }
    #expect(!unlocked)
    #expect(daemon.asked.filter { $0 == "daemon.unlock" }.count == 1)
}

@Test @MainActor func closingThePaletteStopsWaitingForUnlock() async {
    let daemon = LockedDaemon()
    let model = PaletteModel(daemon: daemon) { _ in }
    model.reset()
    await settle()
    model.unlock()
    model.cancelUnlock()
    await settle()
    #expect(model.gate == .locked)
    #expect(!daemon.asked.contains("daemon.unlock"))
}

@Test @MainActor func startsFromUniversalAutofillCandidates() {
    let model = PaletteModel(daemon: FakeDaemon()) { _ in }
    model.present(candidates: [FillCandidate(id: "a", title: "GitHub", subtitle: "octo", reason: "website")])
    #expect(model.rows.map(\.id) == ["a"])
}
#endif
