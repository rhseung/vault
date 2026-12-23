#if os(macOS)
import Foundation
import ServiceManagement

public enum DaemonAgent {
    static let label = "me.rhseung.vault.daemon"
    static let plistName = "me.rhseung.vault.daemon.plist"

    // CLI와 브라우저 확장은 vaultd 소켓으로만 앱에 닿는다. 번들의 LaunchAgent는 등록해야 launchd가 띄워 준다.
    public static func register() {
        let service = SMAppService.agent(plistName: plistName)
        switch service.status {
        case .enabled:
            // 로그인 항목에는 켜져 있어도 launchctl bootout 등으로 launchd에서 내려가면 다시 뜨지 않는다. 그때는 다시 등록한다.
            guard !isLoaded() else { return }
            try? service.unregister()
            try? service.register()
        case .requiresApproval:
            SMAppService.openSystemSettingsLoginItems()
        default:
            do {
                try service.register()
            } catch {
                if service.status == .requiresApproval { SMAppService.openSystemSettingsLoginItems() }
            }
        }
    }

    private static func isLoaded() -> Bool {
        let launchctl = Process()
        launchctl.executableURL = URL(fileURLWithPath: "/bin/launchctl")
        launchctl.arguments = ["print", "gui/\(getuid())/\(label)"]
        launchctl.standardOutput = FileHandle.nullDevice
        launchctl.standardError = FileHandle.nullDevice
        guard (try? launchctl.run()) != nil else { return true }
        launchctl.waitUntilExit()
        return launchctl.terminationStatus == 0
    }

    // 앱이 업데이트돼도 launchd는 메모리에 떠 있는 옛 vaultd를 계속 돌린다.
    public static func restart() {
        let launchctl = Process()
        launchctl.executableURL = URL(fileURLWithPath: "/bin/launchctl")
        launchctl.arguments = ["kickstart", "-k", "gui/\(getuid())/\(label)"]
        try? launchctl.run()
    }
}
#endif
