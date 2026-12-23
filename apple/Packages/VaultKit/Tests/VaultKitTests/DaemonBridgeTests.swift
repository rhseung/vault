#if os(macOS)
import Foundation
import Testing

@testable import VaultKit

private final class FakeDaemon: DaemonCalling, @unchecked Sendable {
    var locked = true
    var requested = false
    var idleLocked = false
    var running = true
    var ops: [String] = []

    func call(_ op: String, input: JSONValue) throws -> JSONValue {
        guard running else { throw DaemonError.unavailable }
        if op != "daemon.status" { ops.append(op) }
        switch op {
        case "daemon.unlock":
            locked = false
            idleLocked = false
            requested = false
        case "daemon.lock": locked = true
        case "daemon.unlock-declined": requested = false
        default: break
        }
        return .object([
            "locked": .bool(locked), "idle_locked": .bool(idleLocked), "unlock_requested": .bool(requested),
            "grant_key": .bool(true), "revision": .number(1),
        ])
    }

    func callApproved(_ op: String, input: JSONValue, timeout: Duration) throws -> JSONValue {
        try call(op, input: input)
    }
}

@MainActor
private final class FakeApp {
    var open = false
    var asked = 0
    var cancels = false
    var copy = 1

    func bridge(_ daemon: FakeDaemon) -> DaemonBridge {
        DaemonBridge(
            client: daemon,
            isOpen: { self.open },
            unlock: {
                self.asked += 1
                if self.cancels { throw VaultSessionError.cancelled }
                self.open = true
            },
            copyRevision: { self.copy },
            handoff: { .object([:]) },
            receive: { _ in }
        )
    }
}

@MainActor
struct DaemonBridgeTests {
    private let daemon = FakeDaemon()
    private let app = FakeApp()

    @Test func theDaemonFollowsTheApp() async {
        let bridge = app.bridge(daemon)
        await bridge.tick()
        #expect(daemon.locked)
        app.open = true
        await bridge.tick()
        #expect(!daemon.locked)
        app.open = false
        await bridge.tick()
        #expect(daemon.locked)
        #expect(app.asked == 0)
    }

    @Test func aDaemonLockedOnItsOwnStaysLockedUntilAsked() async {
        let bridge = app.bridge(daemon)
        app.open = true
        await bridge.tick()
        daemon.locked = true
        await bridge.tick()
        #expect(daemon.locked)
        daemon.requested = true
        await bridge.tick()
        #expect(!daemon.locked)
        #expect(app.asked == 0)
    }

    @Test func anOpenAppKeepsTheDaemonOpen() async {
        let bridge = app.bridge(daemon)
        app.open = true
        await bridge.tick()
        await bridge.tick()
        await bridge.tick()
        #expect(daemon.ops.filter { $0 == "daemon.keep-open" }.count == 1)
        daemon.locked = true
        daemon.idleLocked = true
        await bridge.tick()
        #expect(!daemon.locked)
        #expect(app.asked == 0)
    }

    @Test func changesInTheAppReachAnOpenDaemonOnce() async {
        let bridge = app.bridge(daemon)
        app.open = true
        await bridge.tick()
        await bridge.tick()
        #expect(!daemon.ops.contains("daemon.refresh"))
        app.copy = 2
        await bridge.tick()
        await bridge.tick()
        #expect(daemon.ops.filter { $0 == "daemon.refresh" }.count == 1)
    }

    @Test func aDaemonLeftOpenIsLockedWhenTheAppStartsLocked() async {
        let bridge = app.bridge(daemon)
        daemon.locked = false
        await bridge.tick()
        #expect(daemon.locked)
    }

    @Test func aRestartedDaemonIsOpenedAgain() async {
        let bridge = app.bridge(daemon)
        app.open = true
        await bridge.tick()
        daemon.running = false
        await bridge.tick()
        daemon.running = true
        daemon.locked = true
        await bridge.tick()
        #expect(!daemon.locked)
    }

    @Test func aRequestOpensTheAppOnceAndCancellingStaysQuiet() async {
        let bridge = app.bridge(daemon)
        app.cancels = true
        daemon.requested = true
        await bridge.tick()
        await bridge.tick()
        #expect(app.asked == 1)
        #expect(daemon.locked)
        daemon.requested = true
        await bridge.tick()
        #expect(app.asked == 2)
    }

    @Test func aRequestHandsTheKeysOverAfterTheAppOpens() async {
        let bridge = app.bridge(daemon)
        daemon.requested = true
        await bridge.tick()
        #expect(app.asked == 1)
        #expect(!daemon.locked)
        app.open = false
        await bridge.tick()
        #expect(daemon.locked)
    }
}
#endif
