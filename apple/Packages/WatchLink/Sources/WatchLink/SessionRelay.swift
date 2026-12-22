#if os(iOS) || os(watchOS)
import Foundation
import WatchConnectivity

// WCSession 콜백은 아무 스레드에서나 온다. 사전([String: Any])은 여기서 Data로 꺼내고 Sendable 값만 넘긴다.
final class SessionRelay: NSObject, WCSessionDelegate, Sendable {
    let activated: @Sendable (_ context: Data?) -> Void
    let context: @Sendable (Data) -> Void
    let answer: @Sendable (Data) -> Void

    init(
        activated: @escaping @Sendable (Data?) -> Void,
        context: @escaping @Sendable (Data) -> Void,
        answer: @escaping @Sendable (Data) -> Void
    ) {
        self.activated = activated
        self.context = context
        self.answer = answer
    }

    func session(_ session: WCSession, activationDidCompleteWith activationState: WCSessionActivationState, error: Error?) {
        guard activationState == .activated else { return }
        activated(session.receivedApplicationContext[WatchKeys.payload] as? Data)
    }

    func session(_ session: WCSession, didReceiveApplicationContext applicationContext: [String: Any]) {
        if let data = applicationContext[WatchKeys.payload] as? Data { context(data) }
    }

    func session(_ session: WCSession, didReceiveMessage message: [String: Any]) {
        if let data = message[WatchKeys.answer] as? Data { answer(data) }
    }

    #if os(iOS)
    func sessionDidBecomeInactive(_ session: WCSession) {}

    // 다른 워치로 바꾸면 새 워치와 다시 연결한다.
    func sessionDidDeactivate(_ session: WCSession) {
        session.activate()
    }
    #endif
}
#endif
