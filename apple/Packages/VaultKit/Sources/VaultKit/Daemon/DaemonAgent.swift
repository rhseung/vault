#if os(macOS)
import ServiceManagement

public enum DaemonAgent {
    static let plistName = "me.rhseung.vault.daemon.plist"

    // CLI와 브라우저 확장은 vaultd 소켓으로만 앱에 닿는다. 번들의 LaunchAgent는 등록해야 launchd가 띄워 준다.
    public static func register() {
        let service = SMAppService.agent(plistName: plistName)
        switch service.status {
        case .enabled:
            return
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
}
#endif
