#if os(macOS)
import Foundation

// 브라우저 확장이 vault-native-host를 찾도록 브라우저마다 매니페스트를 둔다. CLI `vault browser install`과 같은 파일이다.
public struct NativeMessagingHost: Identifiable, Equatable, Sendable {
    public enum Family: Sendable {
        case chromium, firefox
    }

    public let id: String
    public let name: String
    public let bundleID: String
    public let family: Family
    let profile: String

    public static let hostName = "me.rhseung.vault"
    static let chromeExtension = "cmffolfnmaeaogioljippiibobnnhmfi"
    static let geckoExtension = "vault@rhseung.me"

    public static let all: [NativeMessagingHost] = [
        NativeMessagingHost(
            id: "chrome",
            name: "Chrome",
            bundleID: "com.google.Chrome",
            family: .chromium,
            profile: "Library/Application Support/Google/Chrome"
        ),
        NativeMessagingHost(
            id: "arc",
            name: "Arc",
            bundleID: "company.thebrowser.Browser",
            family: .chromium,
            profile: "Library/Application Support/Arc/User Data"
        ),
        NativeMessagingHost(
            id: "brave",
            name: "Brave",
            bundleID: "com.brave.Browser",
            family: .chromium,
            profile: "Library/Application Support/BraveSoftware/Brave-Browser"
        ),
        NativeMessagingHost(
            id: "edge",
            name: "Edge",
            bundleID: "com.microsoft.edgemac",
            family: .chromium,
            profile: "Library/Application Support/Microsoft Edge"
        ),
        NativeMessagingHost(
            id: "vivaldi",
            name: "Vivaldi",
            bundleID: "com.vivaldi.Vivaldi",
            family: .chromium,
            profile: "Library/Application Support/Vivaldi"
        ),
        NativeMessagingHost(
            id: "firefox",
            name: "Firefox",
            bundleID: "org.mozilla.firefox",
            family: .firefox,
            profile: "Library/Application Support/Mozilla"
        ),
    ]

    // 다른 앱이 매니페스트를 깔며 폴더만 만들어 두기도 해서, 브라우저가 직접 쓰는 파일로 판단한다.
    public func installed(home: URL) -> Bool {
        let marker =
            switch family {
            case .chromium: home.appendingPathComponent(profile).appendingPathComponent("Local State")
            case .firefox: home.appendingPathComponent("Library/Application Support/Firefox/profiles.ini")
            }
        return FileManager.default.fileExists(atPath: marker.path)
    }

    public func manifest(home: URL) -> URL {
        home.appendingPathComponent(profile)
            .appendingPathComponent("NativeMessagingHosts")
            .appendingPathComponent("\(Self.hostName).json")
    }

    public func connected(home: URL) -> Bool {
        FileManager.default.fileExists(atPath: manifest(home: home).path)
    }

    public func connect(home: URL, program: URL) throws {
        var manifest: [String: Any] = [
            "name": Self.hostName,
            "description": "Vault",
            "path": program.path,
            "type": "stdio",
        ]
        switch family {
        case .chromium: manifest["allowed_origins"] = ["chrome-extension://\(Self.chromeExtension)/"]
        case .firefox: manifest["allowed_extensions"] = [Self.geckoExtension]
        }
        let url = self.manifest(home: home)
        try FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
        let data = try JSONSerialization.data(withJSONObject: manifest, options: [.prettyPrinted, .sortedKeys])
        try data.write(to: url, options: .atomic)
    }
}
#endif
