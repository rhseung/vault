#if os(macOS)
import AppKit
import Carbon

// 터미널은 sudo·ssh 비밀번호 프롬프트에서 보안 키보드 입력을 켜 키 입력 흉내를 막는다.
// Apple Events로 탭에 직접 쓰면 그대로 들어간다. 값은 스크립트 원문에 넣지 않고 처리기 인자로 넘긴다.
public struct TerminalInput: Sendable {
    public let bundle: String
    let source: String

    public static let bundles = ["com.apple.Terminal", "com.googlecode.iterm2"]

    public init?(bundle: String) {
        switch bundle {
        case "com.apple.Terminal":
            source = """
                on fill(t)
                    tell application id "com.apple.Terminal" to do script t in selected tab of front window
                end fill
                """
        case "com.googlecode.iterm2":
            source = """
                on fill(t)
                    tell application id "com.googlecode.iterm2" to tell current session of current window to write text t
                end fill
                """
        default:
            return nil
        }
        self.bundle = bundle
    }

    @MainActor
    public func send(_ text: String) -> Bool {
        guard let script = NSAppleScript(source: source) else { return false }
        let call = NSAppleEventDescriptor(
            eventClass: AEEventClass(kASAppleScriptSuite),
            eventID: AEEventID(kASSubroutineEvent),
            targetDescriptor: .currentProcess(),
            returnID: AEReturnID(kAutoGenerateReturnID),
            transactionID: AETransactionID(kAnyTransactionID)
        )
        call.setDescriptor(NSAppleEventDescriptor(string: "fill"), forKeyword: AEKeyword(keyASSubroutineName))
        let arguments = NSAppleEventDescriptor.list()
        arguments.insert(NSAppleEventDescriptor(string: text), at: 1)
        call.setDescriptor(arguments, forKeyword: AEKeyword(keyDirectObject))
        var error: NSDictionary?
        script.executeAppleEvent(call, error: &error)
        return error == nil
    }

    public enum Permission: String, Sendable {
        case allowed
        case denied
        case notAsked = "not-asked"
        case notRunning = "not-running"
    }

    // 묻지 않고 지금 상태만 본다. ask가 참이면 시스템이 허용을 묻는다(앱이 켜져 있어야 한다).
    public func permission(ask: Bool = false) -> Permission {
        let target = NSAppleEventDescriptor(bundleIdentifier: bundle)
        guard let event = target.aeDesc else { return .notRunning }
        let status = AEDeterminePermissionToAutomateTarget(event, typeWildCard, typeWildCard, ask)
        switch status {
        case OSStatus(noErr): return .allowed
        case OSStatus(errAEEventNotPermitted): return .denied
        case OSStatus(errAEEventWouldRequireUserConsent): return .notAsked
        default: return .notRunning
        }
    }
}
#endif
