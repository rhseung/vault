#if os(macOS)
import Foundation
import ServiceManagement

// `vault ssh agent`를 터미널에 띄워 두지 않아도 되게 launchd가 로그인할 때 띄운다. 끄면 등록을 지운다.
public enum SSHAgentService {
    static let plistName = "me.rhseung.vault.ssh-agent.plist"

    public static var isEnabled: Bool {
        SMAppService.agent(plistName: plistName).status == .enabled
    }

    public static func setEnabled(_ enabled: Bool) throws {
        let service = SMAppService.agent(plistName: plistName)
        if enabled {
            try service.register()
            if service.status == .requiresApproval { SMAppService.openSystemSettingsLoginItems() }
        } else {
            try service.unregister()
        }
    }
}
#endif
