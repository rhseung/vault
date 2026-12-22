#if os(macOS)
import AppKit
import ServiceManagement

// 앱 번들 Contents/Library/LoginItems 안의 헬퍼를 로그인 항목으로 켠다. 샌드박스 밖에서 단축키와 AX를 맡는다.
public enum AutofillHelperItem {
    public static let identifier = "me.rhseung.vault.autofill-helper"

    public static func register() {
        let service = SMAppService.loginItem(identifier: identifier)
        guard service.status != .enabled else { return }
        try? service.register()
    }

    @MainActor
    public static func restart() async {
        let running = NSRunningApplication.runningApplications(withBundleIdentifier: identifier)
        guard !running.isEmpty else { return }
        for helper in running { helper.terminate() }
        for _ in 0..<20 where running.contains(where: { !$0.isTerminated }) {
            try? await Task.sleep(for: .milliseconds(100))
        }
        let configuration = NSWorkspace.OpenConfiguration()
        configuration.activates = false
        configuration.createsNewApplicationInstance = true
        let url = Bundle.main.bundleURL.appending(path: "Contents/Library/LoginItems/AutofillHelper.app")
        _ = try? await NSWorkspace.shared.openApplication(at: url, configuration: configuration)
    }
}
#endif
