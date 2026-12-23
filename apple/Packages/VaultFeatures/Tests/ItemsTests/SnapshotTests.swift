#if os(macOS)
import AppKit
import CryptoKit
import SwiftUI
import Testing
import VaultKit
import VaultUI

@testable import Items

// PR 본문에 붙일 맥 창을 CI에서 뽑는다. VAULTUI_SNAPSHOTS가 없으면 아무것도 하지 않는다.
@MainActor
@Test func writesWindowSnapshots() async throws {
    guard let directory = ProcessInfo.processInfo.environment["VAULTUI_SNAPSHOTS"] else { return }
    let folder = URL(fileURLWithPath: directory, isDirectory: true)
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    let model = try seededModel()
    let icons = await prefetchedIcons(model.items.compactMap(\.site))
    for (scene, filter) in [("mac-window", ItemFilter.all), ("mac-security", .atRisk)] {
        model.filter = filter
        model.selection = model.items.first { $0.title == "GitHub" }?.id
        try write(model, scene: scene, icons: icons, to: folder)
    }
    model.filter = .category(.wifi)
    model.selection = model.items.first { $0.title == "GIST-5G" }?.id
    try write(model, scene: "mac-wifi", icons: icons, to: folder)
    model.filter = .all
    model.selection = model.items.first { $0.title == "AWS" }?.id
    model.trash()
    model.filter = .trash
    try write(model, scene: "mac-trash", icons: icons, to: folder)
    model.restore()
    model.filter = .all
    let saved = [
        SavedWiFi(ssid: "GIST-5G", security: "wpa3"),
        SavedWiFi(ssid: "Home", security: "wpa2"),
        SavedWiFi(ssid: "Starbucks", security: "none"),
    ]
    try writeView("mac-wifi-import", to: folder) {
        MacWiFiImport(model: model, initial: saved, initialPicks: ["Home"]) {}
    }
    let last = Date(timeIntervalSince1970: 1_797_552_000)
    try writeView("mac-backup", to: folder) {
        BackupSettingsForm(
            hasKit: true,
            folder: URL(fileURLWithPath: "/Volumes/Backup/Vault", isDirectory: true),
            interval: .constant(.daily),
            lastBackup: last,
            failed: false,
            working: false,
            makeKit: {},
            chooseFolder: {},
            backUpNow: {},
            staticRendering: true
        )
        .environment(\.locale, Locale(identifier: "ko_KR"))
    }
    let key = try Recovery.makeKit(rootKey: Data(repeating: 1, count: 32), account: "snapshot").text
    try writeView("mac-recovery-key", to: folder) {
        RecoveryKeySheet(title: "백업에서 복원", submit: { _ in }, staticKey: key)
            .background(.token(Tokens.Colors.background))
    }
}

@MainActor
@Test func writesPasswordHistorySnapshot() throws {
    guard let directory = ProcessInfo.processInfo.environment["VAULTUI_SNAPSHOTS"] else { return }
    let folder = URL(fileURLWithPath: directory, isDirectory: true)
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    let model = try seededModel()
    model.selection = model.items.first { $0.title == "GitHub" }?.id
    let field = try #require(model.historyField)
    let day: UInt64 = 86_400_000
    let entries = [
        FieldRevision(value: "fake-old-password-3", atMs: 1_797_552_000_000, counter: 0, device: "mac"),
        FieldRevision(value: "fake-old-password-2", atMs: 1_797_552_000_000 - 40 * day, counter: 0, device: "iphone"),
        FieldRevision(value: "fake-old-password-1", atMs: 1_797_552_000_000 - 200 * day, counter: 0, device: "mac"),
    ]
    try writeView("mac-password-history", to: folder) {
        FieldHistorySheet(model: model, field: field, initial: entries, shown: [entries[1].id], staticRendering: true) {}
            .environment(\.locale, Locale(identifier: "ko_KR"))
            .environment(\.timeZone, TimeZone(identifier: "Asia/Seoul") ?? .current)
    }
}

@MainActor
@Test func writesScreenCodeSnapshot() throws {
    guard let directory = ProcessInfo.processInfo.environment["VAULTUI_SNAPSHOTS"] else { return }
    let folder = URL(fileURLWithPath: directory, isDirectory: true)
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    let screen = ScreenCodeModel(items: try seededModel())
    var findings = ScreenFindings()
    findings.otpLinks = [
        "otpauth://totp/AWS:root?secret=JBSWY3DPEHPK3PXP&issuer=AWS",
        "otpauth://totp/Kakao:test?secret=KRSXG5CTMVRXEZLU&issuer=Kakao",
    ]
    findings.recoveryCodes = ["fake1-aaaa", "fake2-bbbb", "fake3-cccc"]
    findings.recoveryCodesTitled = true
    findings.website = "console.aws.amazon.com"
    screen.load(findings)
    try writeView("mac-screen-code", to: folder) {
        ScreenCodePanel(model: screen, staticRendering: true)
            .padding(24)
    }
    let late = ScreenCodeModel(items: try seededModel())
    var qr = ScreenFindings()
    qr.otpLinks = [findings.otpLinks[0]]
    late.load(qr, isReadingText: true)
    try writeLivePanel("mac-screen-code-reading", late, to: folder)
    _ = try late.items.engine.createAccount(rootKey: Data(repeating: 7, count: 32), account: "acct")
    late.save()
    findings.otpLinks = qr.otpLinks
    late.load(findings)
    try writeLivePanel("mac-screen-code-late", late, to: folder)
}

@MainActor
private func writeLivePanel(_ scene: String, _ model: ScreenCodeModel, to folder: URL) throws {
    for scheme in [ColorScheme.light, .dark] {
        let panel = ScreenCodePanel(model: model).padding(24)
        let rep = try liveRender(panel, size: CGSize(width: Tokens.Size.panel + 48, height: 240), scheme: scheme)
        let data = try #require(rep.representation(using: .png, properties: [:]))
        try data.write(to: folder.appendingPathComponent("\(scene)-\(scheme == .dark ? "dark" : "light").png"))
    }
}

@MainActor
@Test func writesIconPickerSnapshot() async throws {
    guard let directory = ProcessInfo.processInfo.environment["VAULTUI_SNAPSHOTS"] else { return }
    let folder = URL(fileURLWithPath: directory, isDirectory: true)
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    let icons = await prefetchedIcons(["github.com"])
    try writeView("mac-item-icon", to: folder) {
        ItemIconPicker(
            item: ItemIconPicker.Item(type: "login", title: "GitHub", color: "indigo", icon: "emoji:🐙"),
            choices: IconChoices(
                sites: ["github.com", "gist.github.com"],
                apps: ["com.apple.Safari", "com.apple.Terminal"],
                icon: "emoji:🐙"
            ),
            paint: { _ in },
            choose: { _ in },
            staticRendering: true
        )
        .environment(\.siteIcons, icons)
        .background(.token(Tokens.Colors.card))
    }
}

@MainActor
@Test func writesSiteRulesSnapshot() throws {
    guard let directory = ProcessInfo.processInfo.environment["VAULTUI_SNAPSHOTS"] else { return }
    let folder = URL(fileURLWithPath: directory, isDirectory: true)
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    let rules = [
        SiteRuleEntry(host: "portal.gist.ac.kr", signature: "id:stdNo", fill: "kind", kind: "student-id", item: nil, field: nil)
    ]
    try writeView("mac-site-rules", to: folder) {
        SiteRulesList(
            rules: rules,
            neverSave: ["bank.example.com"],
            autosubmit: .constant(true),
            target: { _ in "학번" },
            forget: { _, _ in }
        )
        .background(.token(Tokens.Colors.background))
    }
}

@MainActor
func writeView(_ scene: String, to folder: URL, @ViewBuilder content: () -> some View) throws {
    for scheme in [ColorScheme.light, .dark] {
        let name = scheme == .dark ? "dark" : "light"
        let appearance: NSAppearance.Name = scheme == .dark ? .darkAqua : .aqua
        var data: Data?
        NSAppearance(named: appearance)?
            .performAsCurrentDrawingAppearance {
                let renderer = ImageRenderer(content: content().environment(\.colorScheme, scheme))
                renderer.scale = 2
                data = renderer.nsImage?.tiffRepresentation
                    .flatMap(NSBitmapImageRep.init(data:))?
                    .representation(using: .png, properties: [:])
            }
        try #require(data).write(to: folder.appendingPathComponent("\(scene)-\(name).png"))
    }
}

@MainActor
func write(_ model: ItemsModel, scene: String, icons: SiteIconLoader, to folder: URL) throws {
    for scheme in [ColorScheme.light, .dark] {
        let name = scheme == .dark ? "dark" : "light"
        let appearance: NSAppearance.Name = scheme == .dark ? .darkAqua : .aqua
        var data: Data?
        NSAppearance(named: appearance)?
            .performAsCurrentDrawingAppearance {
                let window = VaultWindow(model: model, staticRendering: true)
                    .frame(width: Tokens.Size.windowWidth, height: Tokens.Size.windowHeight)
                    .environment(\.siteIcons, icons)
                    .environment(\.colorScheme, scheme)
                let renderer = ImageRenderer(content: window)
                renderer.scale = 2
                data = renderer.nsImage?.tiffRepresentation
                    .flatMap(NSBitmapImageRep.init(data:))?
                    .representation(using: .png, properties: [:])
            }
        let png = try #require(data)
        try png.write(to: folder.appendingPathComponent("\(scene)-\(name).png"))
        var palette: Data?
        NSAppearance(named: appearance)?
            .performAsCurrentDrawingAppearance {
                let view = ItemColorPalette(type: "login", title: "AWS", current: "orange") { _ in }
                    .background(.token(Tokens.Colors.card))
                    .environment(\.colorScheme, scheme)
                let renderer = ImageRenderer(content: view)
                renderer.scale = 2
                palette = renderer.nsImage?.tiffRepresentation
                    .flatMap(NSBitmapImageRep.init(data:))?
                    .representation(using: .png, properties: [:])
            }
        try #require(palette).write(to: folder.appendingPathComponent("item-colors-\(name).png"))
    }
}

// ImageRenderer는 비동기 작업을 기다리지 않으므로 사이트 아이콘을 미리 받아 둔다. 받지 못하면 글자 아이콘으로 찍힌다.
private func prefetchedIcons(_ hosts: [String]) async -> SiteIconLoader {
    let store = SiteIcons(
        directory: FileManager.default.temporaryDirectory.appendingPathComponent("site-icons-\(UUID().uuidString)"),
        key: SymmetricKey(size: .bits256)
    )
    var found: [String: SiteIconArt] = [:]
    for host in hosts {
        if let icon = await store.icon(for: host) {
            found[host] = SiteIconArt(image: icon.image, fullBleed: icon.fullBleed)
        }
    }
    let icons = found
    return SiteIconLoader(cached: { icons[$0] }, load: { icons[$0] })
}

@MainActor
@Test func writesImportReviewSnapshot() throws {
    guard let directory = ProcessInfo.processInfo.environment["VAULTUI_SNAPSHOTS"] else { return }
    let folder = URL(fileURLWithPath: directory, isDirectory: true)
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    let model = try seededModel()
    let csv = """
        name,url,username,password,note
        GitHub,https://github.com,rhseung,fake-password-9,
        Vercel,https://vercel.com,rhseung,fake-password-8,
        Linear,https://linear.app,rhseung,fake-password-7,
        """
    let received = try CredentialExchange.received(file: "Chrome Passwords.csv", data: Data(csv.utf8))
    model.review(received, from: "Chrome Passwords.csv")
    let review = try #require(model.importReview)
    try writeView("mac-import-review", to: folder) {
        ImportReviewSheet(model: model, review: review, staticRendering: true) {}
    }
}

@MainActor
@Test func writesGeneratorSnapshot() throws {
    guard let directory = ProcessInfo.processInfo.environment["VAULTUI_SNAPSHOTS"] else { return }
    let folder = URL(fileURLWithPath: directory, isDirectory: true)
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    try writeView("mac-generator", to: folder) {
        PasswordGeneratorPanel(initial: "Fake-Pass-Word-0000") { _ in }
    }
}
#endif
