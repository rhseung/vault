#if os(macOS)
import Foundation

// vaultd와 앱 사이의 세 가지 넘겨주기. 데몬은 생체 인증을 직접 묻지 않으므로 앱이 대신 한다.
// 1. 데몬이 뜰 때마다 grant 키를 넘긴다.
// 2. `vault unlock`이나 잠긴 데몬에 온 요청이 `unlock_requested`를 켜면 Touch ID로 금고를 열고 키와 레코드를 넘긴다.
// 3. 데몬에서 바뀐 항목(`vault item edit`, `vault set` 등)을 가져와 CloudKit으로 올린다.
@MainActor
public final class DaemonBridge {
    public typealias Handoff = @MainActor () async throws -> JSONValue
    public typealias Receive = @MainActor (JSONValue) async -> Void

    private let client: DaemonClient
    private let grantKey: GrantKeyStore
    private let handoff: Handoff
    private let receive: Receive
    private var revision: Double?
    private var handing = false
    // Touch ID를 취소하면 데몬은 계속 요청을 켜 두므로, 잠깐 묻지 않아야 창이 끝없이 다시 뜨지 않는다.
    private var quietUntil = ContinuousClock.now

    public init(
        client: DaemonClient = DaemonClient(),
        grantKey: GrantKeyStore = GrantKeyStore(),
        handoff: @escaping Handoff,
        receive: @escaping Receive
    ) {
        self.client = client
        self.grantKey = grantKey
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
            return
        }
        if status["grant_key"]?.bool == false, let key = try? grantKey.load() {
            _ = try? await call("daemon.grant-key", .object(["key": .string(key.base64EncodedString())]))
        }
        if status["unlock_requested"]?.bool == true, !handing, ContinuousClock.now >= quietUntil {
            handing = true
            defer { handing = false }
            if let payload = try? await handoff() {
                _ = try? await call("daemon.unlock", payload)
            } else {
                quietUntil = ContinuousClock.now + .seconds(30)
                _ = try? await call("daemon.unlock-declined")
            }
        }
        guard status["locked"]?.bool == false, let current = status["revision"]?.number, current != revision else { return }
        revision = current
        if let changes = try? await call("daemon.changes") {
            await receive(changes)
        }
    }

    private func call(_ op: String, _ input: JSONValue = .object([:])) async throws -> JSONValue {
        let client = client
        return try await Task.detached { try client.call(op, input: input) }.value
    }
}
#endif
