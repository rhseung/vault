import AppKit
import Observation
import Sparkle
import SwiftUI
import VaultKit

// 새 버전을 받아 두고, 다시 실행해도 잃을 것이 없을 때 설치한다.
@MainActor
@Observable
final class AppUpdater: NSObject {
    private(set) var isReady = false
    @ObservationIgnored private let lock: VaultLock
    @ObservationIgnored private var install: (() -> Void)?
    @ObservationIgnored private var controller: SPUStandardUpdaterController?

    init(lock: VaultLock) {
        self.lock = lock
        super.init()
    }

    // 직접 빌드한 앱에는 공개 키가 없다. 그 앱을 배포판으로 덮어쓰지 않게 업데이트를 켜지 않는다.
    var isAvailable: Bool {
        !(Bundle.main.object(forInfoDictionaryKey: "SUPublicEDKey") as? String ?? "").isEmpty
    }

    func start() {
        guard isAvailable else { return }
        restartHelpersAfterUpdate()
        controller = SPUStandardUpdaterController(startingUpdater: true, updaterDelegate: self, userDriverDelegate: nil)
    }

    func check() {
        if let install {
            install()
        } else {
            controller?.checkForUpdates(nil)
        }
    }

    private func restartHelpersAfterUpdate() {
        let key = "launchedBuild"
        let build = Bundle.main.object(forInfoDictionaryKey: "CFBundleVersion") as? String
        guard UserDefaults.standard.string(forKey: key) != build else { return }
        UserDefaults.standard.set(build, forKey: key)
        DaemonAgent.restart()
        Task { await AutofillHelperItem.restart() }
    }

    // 데몬이 열려 있으면 에이전트가 시크릿을 쓰는 중일 수 있다. 앱과 데몬이 모두 잠길 때까지 기다린다.
    private func installWhenLocked() async {
        while let install {
            if lock.isLocked, await Self.daemonIsLocked() {
                install()
                return
            }
            try? await Task.sleep(for: .seconds(60))
        }
    }

    private static func daemonIsLocked() async -> Bool {
        await Task.detached {
            guard let status = try? DaemonClient().call("daemon.status") else { return true }
            return status["locked"]?.bool ?? true
        }.value
    }
}

extension AppUpdater: SPUUpdaterDelegate {
    func updater(
        _ updater: SPUUpdater,
        willInstallUpdateOnQuit item: SUAppcastItem,
        immediateInstallationBlock immediateInstallHandler: @escaping () -> Void
    ) -> Bool {
        install = immediateInstallHandler
        isReady = true
        Task { await installWhenLocked() }
        return true
    }
}

struct UpdateCommands: Commands {
    let updater: AppUpdater

    var body: some Commands {
        CommandGroup(after: .appInfo) {
            if updater.isAvailable {
                Button(updater.isReady ? "업데이트하고 다시 시작" : "업데이트 확인…") { updater.check() }
            }
        }
    }
}
