#if os(macOS)
import AppKit
import AuthenticationServices
import Observation
import SafariServices
import VaultKit

// 화면이 부르는 시스템 동작. 테스트와 스냅숏은 가짜를 넣는다.
public struct SetupSystem {
    public var appURL: @MainActor (String) -> URL?
    public var appIcon: @MainActor (URL) -> NSImage?
    public var home: URL
    public var nativeHost: URL
    public var open: @MainActor (_ page: String?, _ app: URL) -> Void
    public var openProviderSettings: @MainActor () async -> Void
    public var pickFile: @MainActor (_ title: String, _ message: String) async -> URL?
    public var askPassword: @MainActor (_ name: String) -> String?
    public var alert: @MainActor (_ message: String) -> Void

    public init(
        appURL: @escaping @MainActor (String) -> URL?,
        appIcon: @escaping @MainActor (URL) -> NSImage? = { _ in nil },
        home: URL,
        nativeHost: URL,
        open: @escaping @MainActor (String?, URL) -> Void = { _, _ in },
        openProviderSettings: @escaping @MainActor () async -> Void = {},
        pickFile: @escaping @MainActor (String, String) async -> URL? = { _, _ in nil },
        askPassword: @escaping @MainActor (String) -> String? = { _ in nil },
        alert: @escaping @MainActor (String) -> Void = { _ in }
    ) {
        self.appURL = appURL
        self.appIcon = appIcon
        self.home = home
        self.nativeHost = nativeHost
        self.open = open
        self.openProviderSettings = openProviderSettings
        self.pickFile = pickFile
        self.askPassword = askPassword
        self.alert = alert
    }
}

// 파일을 읽어 금고에 넣고 들어온 항목 수를 돌려준다. 값은 이 모델을 거치지 않는다.
public typealias SetupImporter = @MainActor (_ name: String, _ data: Data, _ password: String?) throws -> Int

@MainActor
@Observable
public final class SetupModel {
    public private(set) var providerEnabled = false
    public private(set) var safariEnabled = false
    public private(set) var codesChosen: Bool
    public private(set) var sources: [MoveSource] = []
    public private(set) var browsers: [NativeMessagingHost] = []
    public private(set) var connected: Set<String> = []
    public private(set) var moved: [String: Int]
    public private(set) var turnedOff: Set<String>
    public var methods: UnlockMethods {
        didSet {
            guard methods != oldValue else { return }
            methods.save(appGroup: appGroup)
            apply(methods)
        }
    }

    public static let safariExtension = "me.rhseung.vault.safari"
    private let appGroup: String
    private let apply: @MainActor (UnlockMethods) -> Void
    private let importer: SetupImporter
    private let system: SetupSystem
    private let defaults: UserDefaults

    public init(
        appGroup: String,
        system: SetupSystem = .live,
        importer: @escaping SetupImporter = { _, _, _ in 0 },
        apply: @escaping @MainActor (UnlockMethods) -> Void = { _ in }
    ) {
        self.appGroup = appGroup
        self.system = system
        self.importer = importer
        self.apply = apply
        defaults = UserDefaults(suiteName: appGroup) ?? .standard
        codesChosen = defaults.bool(forKey: "setup.codes")
        moved = defaults.dictionary(forKey: "setup.moved") as? [String: Int] ?? [:]
        turnedOff = Set(defaults.stringArray(forKey: "setup.off") ?? [])
        methods = UnlockMethods.load(appGroup: appGroup)
        detect()
    }

    private var steps: [Bool] {
        [providerEnabled, safariEnabled, codesChosen, methods.contains(.biometry), methods.contains(.watch)]
            + sources.map { moved[$0.id] != nil && turnedOff.contains($0.id) }
            + browsers.map { connected.contains($0.id) }
    }

    public var total: Int { steps.count }
    public var done: Int { steps.filter { $0 }.count }

    public func refresh() async {
        detect()
        providerEnabled = await CredentialIdentities.isEnabled()
        safariEnabled = await withCheckedContinuation { continuation in
            SFSafariExtensionManager.getStateOfSafariExtension(withIdentifier: Self.safariExtension) { state, _ in
                continuation.resume(returning: state?.isEnabled ?? false)
            }
        }
    }

    private func detect() {
        sources = MoveSource.all.filter { system.appURL($0.bundleID) != nil }
        browsers = NativeMessagingHost.all.filter { $0.installed(home: system.home) }
        connected = Set(browsers.filter { $0.connected(home: system.home) }.map(\.id))
    }

    func icon(bundleID: String) -> NSImage? {
        system.appURL(bundleID).flatMap(system.appIcon)
    }

    func turnOnProvider() async {
        _ = await ASSettingsHelper.requestToTurnOnCredentialProviderExtension()
        await refresh()
    }

    func openSafariSettings() {
        SFSafariApplication.showPreferencesForExtension(withIdentifier: Self.safariExtension) { _ in }
    }

    func openCodeSettings() async {
        try? await ASSettingsHelper.openVerificationCodeAppSettings()
        codesChosen = true
        defaults.set(true, forKey: "setup.codes")
    }

    func move(_ source: MoveSource) async {
        guard let app = system.appURL(source.bundleID) else { return }
        switch source.route {
        case .exchange:
            system.open(nil, app)
            record(source, count: moved[source.id] ?? 0)
        case .file(let format):
            let guide = CredentialExchange.guide(format: format)
            guard let file = await system.pickFile("\(source.name)에서 가져오기", guide) else { return }
            importFile(file, from: source)
        }
    }

    func importFile(_ file: URL, from source: MoveSource) {
        guard let data = try? Data(contentsOf: file) else {
            system.alert("파일을 읽지 못했습니다")
            return
        }
        do {
            record(source, count: try importer(file.lastPathComponent, data, nil))
        } catch CredentialExchange.FileProblem.needsPassword {
            guard let password = system.askPassword(file.lastPathComponent) else { return }
            do {
                record(source, count: try importer(file.lastPathComponent, data, password))
            } catch {
                system.alert(Self.message(error))
            }
        } catch {
            system.alert(Self.message(error))
        }
    }

    private static func message(_ error: Error) -> String {
        switch error {
        case CredentialExchange.FileProblem.unknown: "어느 앱에서 내보낸 파일인지 알 수 없습니다"
        case CredentialExchange.FileProblem.wrongPassword: "파일 암호가 맞지 않습니다"
        default: "가져오지 못했습니다"
        }
    }

    private func record(_ source: MoveSource, count: Int) {
        moved[source.id] = count
        defaults.set(moved, forKey: "setup.moved")
    }

    func turnOff(_ source: MoveSource) async {
        switch source.off {
        case .provider: await system.openProviderSettings()
        case .page(let page):
            if let app = system.appURL(source.bundleID) { system.open(page, app) }
        }
        turnedOff.insert(source.id)
        defaults.set(Array(turnedOff), forKey: "setup.off")
    }

    func connect(_ browser: NativeMessagingHost) {
        do {
            try browser.connect(home: system.home, program: system.nativeHost)
            connected.insert(browser.id)
        } catch {
            system.alert("\(browser.name)에 연결하지 못했습니다")
        }
    }

    func set(_ method: UnlockMethods, on: Bool) {
        if on { methods.insert(method) } else { methods.remove(method) }
    }

    // 스냅숏에서 쓰는 상태.
    func preview(provider: Bool, safari: Bool, codes: Bool, moved: [String: Int] = [:], off: Set<String> = []) {
        providerEnabled = provider
        safariEnabled = safari
        codesChosen = codes
        self.moved = moved
        turnedOff = off
    }
}

extension SetupSystem {
    public static var live: SetupSystem {
        SetupSystem(
            appURL: { NSWorkspace.shared.urlForApplication(withBundleIdentifier: $0) },
            appIcon: { NSWorkspace.shared.icon(forFile: $0.path) },
            home: FileManager.default.homeDirectoryForCurrentUser,
            nativeHost: Bundle.main.bundleURL.appendingPathComponent("Contents/MacOS/vault-native-host"),
            open: { page, app in
                let configuration = NSWorkspace.OpenConfiguration()
                if let page, let url = URL(string: page) {
                    NSWorkspace.shared.open([url], withApplicationAt: app, configuration: configuration)
                } else {
                    NSWorkspace.shared.openApplication(at: app, configuration: configuration)
                }
            },
            openProviderSettings: { try? await ASSettingsHelper.openCredentialProviderAppSettings() },
            pickFile: { title, message in
                let panel = NSOpenPanel()
                panel.title = title
                panel.message = message
                panel.allowsMultipleSelection = false
                panel.canChooseDirectories = false
                return await panel.begin() == .OK ? panel.url : nil
            },
            askPassword: { name in
                let alert = NSAlert()
                alert.messageText = "\(name) 암호"
                let field = NSSecureTextField(frame: NSRect(x: 0, y: 0, width: 240, height: 24))
                alert.accessoryView = field
                alert.addButton(withTitle: "열기")
                alert.addButton(withTitle: "취소")
                alert.window.initialFirstResponder = field
                return alert.runModal() == .alertFirstButtonReturn ? field.stringValue : nil
            },
            alert: { message in
                let alert = NSAlert()
                alert.messageText = message
                alert.runModal()
            }
        )
    }
}
#endif
