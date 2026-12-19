#if os(macOS)
import ServiceManagement

// 앱 번들 Contents/Library/LoginItems 안의 헬퍼를 로그인 항목으로 켠다. 샌드박스 밖에서 단축키와 AX를 맡는다.
public enum AutofillHelperItem {
    public static let identifier = "me.rhseung.vault.autofill-helper"

    public static func register() {
        let service = SMAppService.loginItem(identifier: identifier)
        guard service.status != .enabled else { return }
        try? service.register()
    }
}
#endif
