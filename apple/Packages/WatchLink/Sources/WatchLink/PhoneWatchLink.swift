#if os(iOS)
import Foundation
import WatchConnectivity

// 아이폰 쪽. 금고를 연 상태에서 즐겨찾기 묶음을 워치로 보내고, 워치에서 온 승인 답을 넘긴다.
@MainActor
public final class PhoneWatchLink {
    public var onAnswer: ((WatchAnswer) async -> Void)?
    private var relay: SessionRelay?
    private var waiting: WatchPayload?
    private var activated = false
    private var last: Data?

    public init() {}

    public func start() {
        guard WCSession.isSupported(), relay == nil else { return }
        let relay = SessionRelay(
            activated: { _ in Task { @MainActor [weak self] in self?.didActivate() } },
            context: { _ in },
            answer: { data in
                guard let answer = try? JSONDecoder().decode(WatchAnswer.self, from: data) else { return }
                Task { @MainActor [weak self] in await self?.onAnswer?(answer) }
            }
        )
        self.relay = relay
        WCSession.default.delegate = relay
        WCSession.default.activate()
    }

    // 같은 묶음은 다시 보내지 않는다. 빈 묶음을 보내면 워치가 가진 것을 지운다.
    public func send(_ payload: WatchPayload) {
        guard activated else {
            waiting = payload
            return
        }
        let session = WCSession.default
        guard session.isPaired, session.isWatchAppInstalled, let data = try? payload.encoded(), data != last else { return }
        do {
            try session.updateApplicationContext([WatchKeys.payload: data])
            last = data
        } catch {
            last = nil
        }
    }

    private func didActivate() {
        activated = true
        if let waiting {
            self.waiting = nil
            send(waiting)
        }
    }
}
#endif
