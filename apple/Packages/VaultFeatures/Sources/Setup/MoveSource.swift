#if os(macOS)
import Foundation

// 이 Mac에서 비밀번호를 맡고 있을 수 있는 곳. 앱이 깔려 있으면 옮겨 오기 목록에 나온다.
public struct MoveSource: Identifiable, Equatable, Sendable {
    public enum Route: Equatable, Sendable {
        // 암호 앱의 내보내기에서 Vault를 고르면 자격 증명 교환(CXP)으로 패스키까지 들어온다.
        case exchange
        case file(format: String)
    }

    public enum Off: Equatable, Sendable {
        // 시스템 설정의 자동완성 제공자 목록에서 끈다.
        case provider
        // 브라우저 안의 설정 페이지에서 비밀번호 저장과 자동 채우기를 끈다.
        case page(String)
    }

    public let id: String
    public let name: String
    public let bundleID: String
    public let route: Route
    public let exportPage: String?
    public let off: Off

    public static let all: [MoveSource] = [
        MoveSource(id: "apple", name: "Apple 암호", bundleID: "com.apple.Passwords", route: .exchange, exportPage: nil, off: .provider),
        MoveSource(
            id: "1password",
            name: "1Password",
            bundleID: "com.1password.1password",
            route: .file(format: "1pux"),
            exportPage: nil,
            off: .provider
        ),
        MoveSource(
            id: "bitwarden",
            name: "Bitwarden",
            bundleID: "com.bitwarden.desktop",
            route: .file(format: "bitwarden"),
            exportPage: nil,
            off: .provider
        ),
        chromium("chrome", "Chrome", "com.google.Chrome"),
        chromium("arc", "Arc", "company.thebrowser.Browser"),
        chromium("brave", "Brave", "com.brave.Browser"),
        chromium("edge", "Edge", "com.microsoft.edgemac"),
        chromium("vivaldi", "Vivaldi", "com.vivaldi.Vivaldi"),
        MoveSource(
            id: "firefox",
            name: "Firefox",
            bundleID: "org.mozilla.firefox",
            route: .file(format: "firefox-csv"),
            exportPage: "about:logins",
            off: .page("about:preferences#privacy")
        ),
    ]

    // Chromium 계열은 모두 chrome:// 주소를 받아 자기 비밀번호 관리자 설정을 연다.
    private static func chromium(_ id: String, _ name: String, _ bundleID: String) -> MoveSource {
        MoveSource(
            id: id,
            name: name,
            bundleID: bundleID,
            route: .file(format: "chrome-csv"),
            exportPage: "chrome://password-manager/settings",
            off: .page("chrome://password-manager/settings")
        )
    }
}
#endif
