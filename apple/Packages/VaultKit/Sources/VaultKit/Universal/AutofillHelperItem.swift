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

    // 켜 둔 헬퍼가 다른 자리의 복사본이면 그쪽에 권한을 줘야 한다.
    public static var url: URL {
        NSRunningApplication.runningApplications(withBundleIdentifier: identifier).first?.bundleURL ?? bundledURL
    }

    private static var bundledURL: URL {
        Bundle.main.bundleURL.appending(path: "Contents/Library/LoginItems/AutofillHelper.app")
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
        _ = try? await NSWorkspace.shared.openApplication(at: bundledURL, configuration: configuration)
    }
}
#endif
