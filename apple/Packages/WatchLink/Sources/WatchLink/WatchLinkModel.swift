#if os(watchOS)
import Foundation
import Observation
import WatchConnectivity
import WidgetKit

// 워치 쪽. 아이폰이 보낸 묶음을 키체인에 두고 화면과 컴플리케이션이 읽는다.
@MainActor
@Observable
public final class WatchLinkModel {
    public private(set) var payload: WatchPayload
    @ObservationIgnored private var relay: SessionRelay?
    @ObservationIgnored private let store: WatchStore

    public init(store: WatchStore = WatchStore()) {
        self.store = store
        payload = store.load()
    }

    public func start() {
        guard WCSession.isSupported(), relay == nil else { return }
        let relay = SessionRelay(
            activated: { data in
                guard let data else { return }
                Task { @MainActor [weak self] in self?.receive(data) }
            },
            context: { data in Task { @MainActor [weak self] in self?.receive(data) } },
            answer: { _ in }
        )
        self.relay = relay
        WCSession.default.delegate = relay
        WCSession.default.activate()
    }

    // 아이폰의 Vault가 열려 있어야 서명해 답할 수 있다. 닿지 않으면 보내지 않고 false.
    public func answer(_ id: String, approve: Bool) -> Bool {
        let session = WCSession.default
        guard session.isReachable, let data = try? JSONEncoder().encode(WatchAnswer(id: id, approve: approve)) else { return false }
        session.sendMessage([WatchKeys.answer: data], replyHandler: nil, errorHandler: nil)
        payload.approvals.removeAll { $0.id == id }
        return true
    }

    func receive(_ data: Data) {
        guard let next = try? WatchPayload.decode(data), next != payload else { return }
        payload = next
        try? store.save(next)
        WidgetCenter.shared.reloadAllTimelines()
    }
}
#endif
