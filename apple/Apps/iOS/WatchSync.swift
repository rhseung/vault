import Approvals
import Items
import SwiftUI
import VaultKit
import WatchLink

// 금고가 열려 있는 동안 즐겨찾기 묶음을 워치로 보낸다. 같은 묶음은 PhoneWatchLink가 다시 보내지 않는다.
// 워치에서 온 승인 답은 아이폰의 기기 서명 키로 서명해 맥에 돌려준다.
struct PhoneWatchSync: ViewModifier {
    let services: PhoneServices
    @AppStorage(PhoneWatchSettings.enabledKey) private var enabled = false
    @Environment(\.scenePhase) private var phase

    func body(content: Content) -> some View {
        content
            .task {
                let approvals = services.approvals
                services.watch.onAnswer = { answer in
                    guard let request = approvals.requests.first(where: { $0.id == answer.id }) else { return }
                    if answer.approve {
                        await approvals.approve(request, scope: .once)
                    } else {
                        await approvals.deny(request)
                    }
                }
                services.watch.start()
            }
            .task(id: TaskKey(phase: phase, enabled: enabled)) {
                guard phase == .active else { return }
                while !Task.isCancelled {
                    push()
                    try? await Task.sleep(for: .seconds(10))
                }
            }
    }

    private func push() {
        guard enabled else {
            services.watch.send(.empty)
            return
        }
        guard services.session.engine.isUnlocked else { return }
        let model = services.model
        services.watch.send(
            WatchPayload(
                codes: model.favoriteCodes().map { WatchCode(id: $0.id, title: $0.title, uri: $0.uri) },
                networks: model.favoriteNetworks().map {
                    WatchNetwork(
                        id: $0.id,
                        title: $0.title,
                        ssid: $0.network.ssid,
                        password: $0.network.password,
                        security: $0.network.security,
                        hidden: $0.network.hidden
                    )
                },
                values: model.favoriteValues().map { WatchValue(id: $0.id, title: $0.title, label: $0.label, value: $0.value) },
                approvals: services.approvals.requests.map { WatchApproval(id: $0.id, title: $0.title, agent: $0.agent) }
            )
        )
    }

    private struct TaskKey: Equatable {
        let phase: ScenePhase
        let enabled: Bool
    }
}
