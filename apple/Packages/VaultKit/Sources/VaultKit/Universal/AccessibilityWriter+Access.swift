#if os(macOS)
import AppKit
import ApplicationServices

extension AccessibilityWriter {
    private static let everyApp = "*"

    public static var access: AutofillAccess {
        guard AXIsProcessTrusted() else { return .none }
        return isTrusted(for: everyApp) ? .all : .chosen
    }

    // AXIsProcessTrusted는 앱 하나만 허용돼도 참이다. macOS 27.3부터는 대상 앱을 지정해 물어야 한다.
    public static func isTrusted(for bundle: String) -> Bool {
        check(bundle, prompt: false)
    }

    public static func askForTrust(for bundle: String? = nil) {
        _ = check(bundle ?? everyApp, prompt: true)
    }

    private static func check(_ target: String, prompt: Bool) -> Bool {
        var options: [String: Any] = ["AXTrustedCheckOptionPrompt": prompt]
        // SDK 27.3의 kAXTrustedCheckOptionTargetBundleIdentifier. 그 전 SDK로도 빌드되게 값을 그대로 쓴다.
        if #available(macOS 27.3, *) { options["AXTrustedCheckOptionTargetBundleIdentifier"] = target }
        return AXIsProcessTrustedWithOptions(options as CFDictionary)
    }

    // 값을 통째로 바꾸면 문서에 있던 글이 사라진다. 이미 글이 있는 칸과 여러 줄 칸에는 커서 자리나 고른 곳에만 넣는다.
    // 비밀번호 칸은 남은 값을 지우고 새로 채워야 맞다.
    nonisolated static func keepsText(secure: Bool, role: String?, length: Int) -> Bool {
        !secure && (length > 0 || role == kAXTextAreaRole)
    }

    static func isElectron(_ app: NSRunningApplication) -> Bool {
        guard let bundle = app.bundleURL else { return false }
        let framework = bundle.appendingPathComponent("Contents/Frameworks/Electron Framework.framework")
        return FileManager.default.fileExists(atPath: framework.path)
    }
}
#endif
