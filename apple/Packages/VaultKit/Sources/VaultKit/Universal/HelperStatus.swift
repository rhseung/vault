import Foundation

#if os(macOS)
import AppKit
import ApplicationServices
import Carbon
import Security
#endif

// macOS 27.3부터 앱을 골라 허용할 수 있다. 그때는 고르지 않은 앱을 읽지 못하고, 시스템 전체로 보내는 키 입력도 버려진다.
public enum AutofillAccess: String, Sendable {
    case none
    case chosen
    case all
}

public enum ShortcutProblem: String, Sendable {
    case taken
    case failed
}

// 헬퍼가 데몬에 남기는 권한 상태. 맥 앱(샌드박스)은 헬퍼의 권한을 직접 볼 수 없어 데몬에서 읽는다.
public struct HelperStatus: Sendable, Equatable {
    public var running: Bool
    public var access: AutofillAccess
    // 헬퍼를 서명한 팀. 없으면 임시 서명이라 다시 빌드할 때마다 권한이 풀린다.
    public var team: String?
    public var terminals: [String: String]
    public var secureInputApp: String?
    public var shortcutProblems: [HelperShortcut.Name: ShortcutProblem]

    public init(
        running: Bool = true,
        access: AutofillAccess,
        team: String?,
        terminals: [String: String] = [:],
        secureInputApp: String? = nil,
        shortcutProblems: [HelperShortcut.Name: ShortcutProblem] = [:]
    ) {
        self.running = running
        self.access = access
        self.team = team
        self.terminals = terminals
        self.secureInputApp = secureInputApp
        self.shortcutProblems = shortcutProblems
    }

    public init(_ json: JSONValue) {
        running = json["running"] == .bool(true)
        access = json["access"]?.string.flatMap(AutofillAccess.init(rawValue:)) ?? AutofillAccess.none
        team = json["team"]?.string
        var terminals: [String: String] = [:]
        if case .object(let values)? = json["terminals"] {
            for (bundle, state) in values {
                if let state = state.string { terminals[bundle] = state }
            }
        }
        self.terminals = terminals
        secureInputApp = json["secure_input_app"]?.string
        shortcutProblems = HelperShortcut.Name.allCases.reduce(into: [:]) { problems, name in
            problems[name] = json["shortcut_problems"]?[name.rawValue]?.string.flatMap(ShortcutProblem.init(rawValue:))
        }
    }

    public var json: JSONValue {
        var object: [String: JSONValue] = [
            "running": .bool(running),
            "access": .string(access.rawValue),
            "terminals": .object(terminals.mapValues(JSONValue.string)),
            "shortcut_problems": .object(
                shortcutProblems.reduce(into: [:]) { $0[$1.key.rawValue] = .string($1.value.rawValue) }
            ),
        ]
        if let team { object["team"] = .string(team) }
        if let secureInputApp { object["secure_input_app"] = .string(secureInputApp) }
        return .object(object)
    }
}

// 맥 앱이 헬퍼에게 부탁하는 일. 샌드박스 앱도 이름만 있는 분산 알림은 보낼 수 있다.
public enum HelperRequest: String, CaseIterable, Sendable {
    case askAccessibility = "me.rhseung.vault.helper.ask-accessibility"
    case resetAccessibility = "me.rhseung.vault.helper.reset-accessibility"
    case askTerminal = "me.rhseung.vault.helper.ask-terminal"
    case report = "me.rhseung.vault.helper.report"
    case shortcuts = "me.rhseung.vault.helper.shortcuts"

    public var name: Notification.Name { Notification.Name(rawValue) }
}

#if os(macOS)
extension HelperStatus {
    @MainActor
    public static func current(shortcutProblems: [HelperShortcut.Name: ShortcutProblem] = [:]) -> HelperStatus {
        var terminals: [String: String] = [:]
        for bundle in TerminalInput.bundles {
            terminals[bundle] = TerminalInput(bundle: bundle)?.permission().rawValue
        }
        return HelperStatus(
            access: AccessibilityWriter.access,
            team: signingTeam(),
            terminals: terminals,
            secureInputApp: IsSecureEventInputEnabled() ? secureInputOwner() : nil,
            shortcutProblems: shortcutProblems
        )
    }

    static func signingTeam() -> String? {
        var code: SecCode?
        guard SecCodeCopySelf([], &code) == errSecSuccess, let code else { return nil }
        var staticCode: SecStaticCode?
        guard SecCodeCopyStaticCode(code, [], &staticCode) == errSecSuccess, let staticCode else { return nil }
        var info: CFDictionary?
        let flags = SecCSFlags(rawValue: kSecCSSigningInformation)
        guard SecCodeCopySigningInformation(staticCode, flags, &info) == errSecSuccess,
            let info = info as? [String: Any]
        else { return nil }
        return info[kSecCodeInfoTeamIdentifier as String] as? String
    }

    // 보안 입력을 켠 프로세스. 비밀번호 칸을 연 채로 둔 앱이 다른 앱의 키 입력까지 막는 일이 잦다.
    static func secureInputOwner() -> String? {
        guard let session = CGSessionCopyCurrentDictionary() as? [String: Any],
            let pid = session["kCGSSessionSecureInputPID"] as? Int32
        else { return nil }
        return NSRunningApplication(processIdentifier: pid)?.localizedName
    }
}
#endif
