#if os(macOS)
import AppKit
import AuthenticationServices
import Observation
import SafariServices
import VaultKit

@MainActor
@Observable
public final class SetupModel {
    public private(set) var providerEnabled = false
    public private(set) var safariEnabled = false
    public private(set) var imported: Bool
    public private(set) var codesChosen: Bool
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
    private let defaults: UserDefaults

    public init(appGroup: String, apply: @escaping @MainActor (UnlockMethods) -> Void = { _ in }) {
        self.appGroup = appGroup
        self.apply = apply
        defaults = UserDefaults(suiteName: appGroup) ?? .standard
        imported = defaults.bool(forKey: "setup.imported")
        codesChosen = defaults.bool(forKey: "setup.codes")
        methods = UnlockMethods.load(appGroup: appGroup)
    }

    public static let total = 6

    public var done: Int {
        [providerEnabled, imported, safariEnabled, codesChosen, methods.contains(.biometry), methods.contains(.watch)]
            .filter { $0 }
            .count
    }

    public func refresh() async {
        providerEnabled = await CredentialIdentities.isEnabled()
        safariEnabled = await withCheckedContinuation { continuation in
            SFSafariExtensionManager.getStateOfSafariExtension(withIdentifier: Self.safariExtension) { state, _ in
                continuation.resume(returning: state?.isEnabled ?? false)
            }
        }
    }

    func turnOnProvider() async {
        _ = await ASSettingsHelper.requestToTurnOnCredentialProviderExtension()
        await refresh()
    }

    func openSafariSettings() {
        SFSafariApplication.showPreferencesForExtension(withIdentifier: Self.safariExtension) { _ in }
    }

    // 암호 앱의 내보내기에서 Vault를 고르면 자격 증명 교환으로 들어온다.
    func openPasswords() {
        if let url = NSWorkspace.shared.urlForApplication(withBundleIdentifier: "com.apple.Passwords") {
            NSWorkspace.shared.openApplication(at: url, configuration: .init())
        }
        imported = true
        defaults.set(true, forKey: "setup.imported")
    }

    func openCodeSettings() async {
        try? await ASSettingsHelper.openVerificationCodeAppSettings()
        codesChosen = true
        defaults.set(true, forKey: "setup.codes")
    }

    func set(_ method: UnlockMethods, on: Bool) {
        if on { methods.insert(method) } else { methods.remove(method) }
    }

    // 스냅숏에서 쓰는 상태.
    func preview(provider: Bool, safari: Bool, imported: Bool, codes: Bool) {
        providerEnabled = provider
        safariEnabled = safari
        self.imported = imported
        codesChosen = codes
    }
}
#endif
