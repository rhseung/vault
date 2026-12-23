#if os(macOS)
import AppKit
import Foundation
import Observation
import VaultKit

public struct TerminalRow: Identifiable, Equatable, Sendable {
    public var id: String { bundle }
    public let bundle: String
    public let name: String
    public let permission: TerminalInput.Permission
}

@MainActor
@Observable
public final class AutofillSetupModel {
    public private(set) var status: HelperStatus?
    public private(set) var shortcuts: [HelperShortcut.Name: HelperShortcut] = [
        .fill: .standard(.fill), .palette: .standard(.palette),
    ]
    public private(set) var permissionName = "손쉬운 사용"
    public private(set) var settingsURL = URL(string: "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility")
    private let call: @MainActor (String, JSONValue) throws -> JSONValue
    private let send: @MainActor (HelperRequest) -> Void
    private let open: @MainActor (URL) -> Void
    private let reveal: @MainActor () -> Void
    private let os: String

    public convenience init(client: DaemonClient = DaemonClient(), open: @escaping @MainActor (URL) -> Void) {
        let version = ProcessInfo.processInfo.operatingSystemVersion
        self.init(
            os: "\(version.majorVersion).\(version.minorVersion)",
            send: { request in
                DistributedNotificationCenter.default().postNotificationName(request.name, object: nil, deliverImmediately: true)
            },
            open: open,
            reveal: { NSWorkspace.shared.activateFileViewerSelecting([AutofillHelperItem.url]) },
            call: { op, input in try client.call(op, input: input) }
        )
    }

    init(
        os: String,
        send: @escaping @MainActor (HelperRequest) -> Void,
        open: @escaping @MainActor (URL) -> Void,
        reveal: @escaping @MainActor () -> Void = {},
        call: @escaping @MainActor (String, JSONValue) throws -> JSONValue
    ) {
        self.os = os
        self.send = send
        self.open = open
        self.reveal = reveal
        self.call = call
    }

    public func refresh() {
        if let permission = try? call("autofill.universal-permission", .object(["os": .string(os)])) {
            permissionName = permission["name"]?.string ?? permissionName
            settingsURL = permission["settings_url"]?.string.flatMap(URL.init(string:)) ?? settingsURL
        }
        if let saved = try? call("daemon.shortcuts", .object([:])) {
            var read: [HelperShortcut.Name: HelperShortcut] = [:]
            for name in HelperShortcut.Name.allCases {
                read[name] = HelperShortcut.read(saved, name)
            }
            shortcuts = read
        }
        guard let report = try? call("daemon.helper", .object([:])) else {
            status = nil
            return
        }
        let status = HelperStatus(report)
        self.status = status.running ? status : nil
    }

    // 헬퍼를 켠 뒤에 다른 앱이 같은 단축키를 걸었을 수 있어 화면을 열 때 다시 걸어 본다.
    func checkShortcuts() {
        send(.shortcuts)
    }

    // 헬퍼가 상태를 다시 보내도록 부탁하고, 잠시 뒤 데몬에서 읽는다.
    public func poll() async {
        send(.report)
        try? await Task.sleep(for: .milliseconds(400))
        refresh()
    }

    var terminals: [TerminalRow] {
        guard let status else { return [] }
        return TerminalInput.bundles.compactMap { bundle in
            guard let raw = status.terminals[bundle], let permission = TerminalInput.Permission(rawValue: raw) else { return nil }
            return TerminalRow(bundle: bundle, name: Self.terminalName(bundle), permission: permission)
        }
    }

    static func terminalName(_ bundle: String) -> String {
        bundle == "com.googlecode.iterm2" ? "iTerm" : "터미널"
    }

    func setShortcut(_ name: HelperShortcut.Name, to shortcut: HelperShortcut?) {
        guard (try? call("daemon.shortcuts.set", .object([name.rawValue: shortcut?.json ?? .null]))) != nil else { return }
        shortcuts[name] = shortcut
        send(.shortcuts)
    }

    func turnOnAccessibility() {
        send(.askAccessibility)
        if let settingsURL { open(settingsURL) }
    }

    // 다시 빌드한 헬퍼는 목록에 켜져 있어도 권한이 듣지 않는다. 항목을 지우고 다시 묻는다.
    // macOS 27.3은 물어도 알림을 띄우지 않을 때가 있어 직접 추가할 수 있게 설정도 연다.
    func resetAccessibility() {
        send(.resetAccessibility)
        if let settingsURL { open(settingsURL) }
    }

    func revealHelper() {
        reveal()
    }

    func askTerminal(_ row: TerminalRow) {
        switch row.permission {
        case .denied:
            if let url = URL(string: "x-apple.systempreferences:com.apple.preference.security?Privacy_Automation") { open(url) }
        default:
            send(.askTerminal)
        }
    }
}
#endif
