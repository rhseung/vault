#if os(macOS)
import Foundation

// vaultd와 앱 사이의 네 가지 넘겨주기. 데몬은 생체 인증을 직접 묻지 않으므로 앱이 대신 한다.
// 1. 데몬이 뜰 때마다 grant 키를 넘긴다.
// 2. `vault unlock`이나 잠긴 데몬에 온 요청이 `unlock_requested`를 켜면 Touch ID로 금고를 열고 키와 레코드를 넘긴다.
// 3. 데몬에서 바뀐 항목(`vault item edit`, `vault set` 등)을 가져와 CloudKit으로 올린다.
// 4. 앱을 열면 데몬도 열고, 열려 있는 동안 사본이 바뀌면 다시 넘기고, 앱을 잠그면 데몬도 잠근다.
@MainActor
public final class DaemonBridge {
    public typealias Handoff = @MainActor () async throws -> JSONValue
    public typealias Receive = @MainActor (JSONValue) async -> Void

    private let client: any DaemonCalling
    private let grantKey: GrantKeyStore
    private let isOpen: @MainActor () -> Bool
    private let unlock: @MainActor () async throws -> Void
    private let copyRevision: @MainActor () async -> Int
    private let handoff: Handoff
    private let receive: Receive
    private var revision: Double?
    // 앱이 갑자기 꺼졌다 켜지면 데몬이 열린 채 남아 있을 수 있어, 처음에는 열려 있었다고 보고 잠근다.
    private var appWasOpen = true
    // 앱을 한 번 열 때 한 번만 넘긴다. 그 뒤 확장에서 데몬만 잠그면 다시 열지 않는다.
    private var shared = false
    private var handedCopy: Int?
    // 넘기기가 실패할 때 금고 전체를 매초 다시 보내지 않는다.
    private var retryAt = ContinuousClock.now
    private var keepOpenAt = ContinuousClock.now
    // Touch ID를 취소하면 데몬은 계속 요청을 켜 두므로, 잠깐 묻지 않아야 창이 끝없이 다시 뜨지 않는다.
    private var quietUntil = ContinuousClock.now

    public init(
        client: any DaemonCalling = DaemonClient(),
        grantKey: GrantKeyStore = GrantKeyStore(),
        isOpen: @escaping @MainActor () -> Bool,
        unlock: @escaping @MainActor () async throws -> Void,
        copyRevision: @escaping @MainActor () async -> Int,
        handoff: @escaping Handoff,
        receive: @escaping Receive
    ) {
        self.client = client
        self.grantKey = grantKey
        self.isOpen = isOpen
        self.unlock = unlock
        self.copyRevision = copyRevision
        self.handoff = handoff
        self.receive = receive
    }

    public func watch(every interval: Duration = .seconds(1)) async {
        while !Task.isCancelled {
            await tick()
            try? await Task.sleep(for: interval)
        }
    }

    public func tick() async {
        guard let status = try? await call("daemon.status") else {
            revision = nil
            shared = false
            return
        }
        if status["grant_key"]?.bool == false, let key = try? grantKey.load() {
            _ = try? await call("daemon.grant-key", .object(["key": .string(key.base64EncodedString())]))
        }
        await followApp(status)
        // 앱이 잠겨 있으면 받은 변경을 열 수 없는데 데몬은 이미 넘긴 것으로 친다. 열려 있을 때만 가져온다.
        guard isOpen(), status["locked"]?.bool == false, let current = status["revision"]?.number, current != revision else { return }
        revision = current
        if let changes = try? await call("daemon.changes") {
            await receive(changes)
        }
    }

    private func followApp(_ status: JSONValue) async {
        let locked = status["locked"]?.bool != false
        guard isOpen() else {
            if appWasOpen { await lockDaemon(alreadyLocked: locked) }
            if locked { await answerRequest(status) }
            return
        }
        appWasOpen = true
        // 맥이 잠들어 알림이 끊긴 사이에 무활동으로 잠긴 것은 다시 연다.
        if status["idle_locked"]?.bool == true { shared = false }
        if !locked {
            shared = true
            await keepOpen()
            await refresh()
        } else if shared {
            await answerRequest(status)
        } else if ContinuousClock.now >= retryAt {
            shared = await handOver("daemon.unlock")
            if !shared { retryAt = ContinuousClock.now + .seconds(5) }
        }
    }

    // 데몬은 10분 동안 쓰이지 않으면 스스로 잠근다. 앱이 꺼지면 이 알림이 끊겨 그 시계가 다시 돈다.
    private func keepOpen() async {
        guard ContinuousClock.now >= keepOpenAt else { return }
        if (try? await call("daemon.keep-open")) != nil { keepOpenAt = ContinuousClock.now + .seconds(60) }
    }

    private func answerRequest(_ status: JSONValue) async {
        guard status["unlock_requested"]?.bool == true, ContinuousClock.now >= quietUntil else { return }
        do {
            if !isOpen() { try await unlock() }
            shared = await handOver("daemon.unlock")
        } catch {
            quietUntil = ContinuousClock.now + .seconds(30)
            _ = try? await call("daemon.unlock-declined")
        }
    }

    private func refresh() async {
        guard ContinuousClock.now >= retryAt, await copyRevision() != handedCopy else { return }
        if !(await handOver("daemon.refresh")) { retryAt = ContinuousClock.now + .seconds(5) }
    }

    private func handOver(_ op: String) async -> Bool {
        let copy = await copyRevision()
        guard let payload = try? await handoff() else { return false }
        appWasOpen = true
        guard (try? await call(op, payload)) != nil else { return false }
        handedCopy = copy
        return true
    }

    private func lockDaemon(alreadyLocked: Bool) async {
        if !alreadyLocked, (try? await call("daemon.lock")) == nil { return }
        appWasOpen = false
        shared = false
    }

    private func call(_ op: String, _ input: JSONValue = .object([:])) async throws -> JSONValue {
        let client = client
        return try await Task.detached { try await client.call(op, input: input) }.value
    }
}
#endif
