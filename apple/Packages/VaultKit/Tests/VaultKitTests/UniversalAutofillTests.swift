#if os(macOS)
import Foundation
import Testing

@testable import VaultKit

private final class FakeDaemon: DaemonCalling, @unchecked Sendable {
    var calls: [(String, JSONValue)] = []
    var plan: JSONValue = .object([:])

    func call(_ op: String, input: JSONValue) throws -> JSONValue {
        calls.append((op, input))
        return op == "autofill.universal-plan" ? plan : .object([:])
    }

    func callApproved(_ op: String, input: JSONValue, timeout: Duration) throws -> JSONValue {
        calls.append((op, input))
        return .object([
            "steps": .array([
                .object(["field": .string("username"), "value": .string("octo"), "then": .string("tab")]),
                .object(["field": .string("password"), "value": .string("hunter2"), "then": .string("nothing")]),
            ])
        ])
    }

    func results() -> [JSONValue] {
        calls.filter { $0.0 == "autofill.universal-result" }.map(\.1)
    }
}

@MainActor
private final class FakeWriter: FieldWriter {
    var works: Set<FillMethod>
    var tried: [FillMethod] = []
    var steps: [FillStep] = []

    init(works: Set<FillMethod>) { self.works = works }

    func fill(_ steps: [FillStep], with method: FillMethod) -> Bool {
        tried.append(method)
        self.steps = steps
        return works.contains(method)
    }

    func stillFocused(on context: FocusContext) -> Bool { focusKept }

    var focusKept = true
}

@MainActor
struct UniversalAutofillTests {
    private let context = FocusContext(app: "com.example.chat", secure: true, usernameNearby: true)

    private func plan(_ methods: [String], fill: String = "login") -> JSONValue {
        .object([
            "fill": .string(fill),
            "candidates": .array([
                .object([
                    "item": .string("i1"), "title": .string("Chat"), "subtitle": .string("octo"), "reason": .string("linked"),
                ])
            ]),
            "direct": .bool(true),
            "ask_to_link": .bool(false),
            "methods": .array(methods.map(JSONValue.string)),
            "manual_accessibility": .bool(false),
        ])
    }

    @Test func triesMethodsInOrderUntilOneSticks() async throws {
        let daemon = FakeDaemon()
        daemon.plan = plan(["ax", "keys", "paste"])
        let writer = FakeWriter(works: [.keys])
        let autofill = UniversalAutofill(daemon: daemon, writer: writer, copy: { _ in Issue.record("should not copy") })
        let planned = try await autofill.plan(context)
        #expect(planned.direct)
        #expect(planned.candidates.first?.subtitle == "octo")
        let outcome = await autofill.fill(context, plan: planned, item: "i1", link: false)
        #expect(outcome == .filled(.keys))
        #expect(writer.tried == [.ax, .keys])
        #expect(writer.steps.map(\.tabAfter) == [true, false])
        let results = daemon.results()
        #expect(results.map { $0["method"]?.string } == ["ax", "keys"])
        #expect(results.map { $0["ok"] } == [.bool(false), .bool(true)])
    }

    @Test func typesNothingWhenFocusMovedDuringApproval() async throws {
        let daemon = FakeDaemon()
        daemon.plan = plan(["keys"])
        let writer = FakeWriter(works: [.keys])
        writer.focusKept = false
        let autofill = UniversalAutofill(daemon: daemon, writer: writer, copy: { _ in Issue.record("should not copy") })
        let planned = try await autofill.plan(context)
        let outcome = await autofill.fill(context, plan: planned, item: "i1", link: false)
        #expect(outcome == .failed("focus moved"))
        #expect(writer.tried.isEmpty)
    }

    @Test func copiesTheLastValueWhenNothingWorks() async throws {
        let daemon = FakeDaemon()
        daemon.plan = plan(["paste", "ax"])
        var copied: [String] = []
        let autofill = UniversalAutofill(daemon: daemon, writer: FakeWriter(works: []), copy: { copied.append($0) })
        let planned = try await autofill.plan(context)
        let outcome = await autofill.fill(context, plan: planned, item: "i1", link: true)
        #expect(outcome == .copied)
        #expect(copied == ["hunter2"])
        #expect(daemon.results().last?["link"] == .bool(true))
    }

    @Test func remembersTheItemSoTheNextPressAsksForItsCode() async throws {
        let daemon = FakeDaemon()
        daemon.plan = plan(["ax"])
        var clock = ContinuousClock.now
        let autofill = UniversalAutofill(daemon: daemon, writer: FakeWriter(works: [.ax]), copy: { _ in }, now: { clock })
        let planned = try await autofill.plan(context)
        _ = await autofill.fill(context, plan: planned, item: "i1", link: false)
        _ = try await autofill.plan(context)
        #expect(daemon.calls.last { $0.0 == "autofill.universal-plan" }?.1["recent"] == .string("i1"))
        clock = clock.advanced(by: .seconds(600))
        _ = try await autofill.plan(context)
        #expect(daemon.calls.last { $0.0 == "autofill.universal-plan" }?.1["recent"] == nil)
    }

    @Test func sendsTheFocusAsTheCoreExpects() {
        let json = FocusContext(app: "a", url: "https://x.example", label: "Password", secureInput: true).json(recent: nil)
        #expect(json["focus"]?["label"] == .string("Password"))
        #expect(json["url"] == .string("https://x.example"))
        #expect(json["secure_input"] == .bool(true))
        #expect(json["recent"] == nil)
    }
}

@Test func documentsKeepTheirText() {
    #expect(AccessibilityWriter.keepsText(secure: false, role: "AXTextArea", length: 12))
    #expect(AccessibilityWriter.keepsText(secure: false, role: "AXTextArea", length: 0))
    #expect(AccessibilityWriter.keepsText(secure: false, role: "AXTextField", length: 3))
    #expect(!AccessibilityWriter.keepsText(secure: false, role: "AXTextField", length: 0))
    #expect(!AccessibilityWriter.keepsText(secure: true, role: "AXTextField", length: 8))
}
#endif
