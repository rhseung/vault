import Foundation
import Testing
import VaultKit

@testable import Items

@MainActor
@Test func readsACardPhotoIntoADraftAndSavesIt() throws {
    let model = try seededModel()
    let lines = ["SAMPLE BANK", "4242 4242 4242 4242", "VALID THRU 04/28", "HONG GILDONG"]
    let draft = try #require(model.readScannedText(lines, kind: .card))
    #expect(draft.type == "card")
    #expect(draft.fields.first { $0.id == "number" }?.value == "4242424242424242")
    #expect(draft.fields.first { $0.id == "expiry" }?.value == "2028-04")
    #expect(draft.fields.first { $0.id == "code" }?.concealed == true)
    model.saveScanDraft(draft)
    #expect(model.detail?.type == "card")
    #expect(model.detail?.title == "카드")
}

@MainActor
@Test func savesTwoFactorAndWifiCodes() throws {
    let model = try seededModel()
    let before = model.allCount
    #expect(model.saveScannedCode("otpauth://totp/Example:me?secret=JBSWY3DPEHPK3PXP&issuer=Example") != .unknown)
    #expect(model.saveScannedCode("WIFI:T:WPA;S:Cafe;P:fake-wifi-pass;;") != .unknown)
    #expect(model.allCount == before + 2)
    #expect(model.saveScannedCode("https://example.com") == .unknown)
}

@MainActor
@Test func shortcutsCopyByTitleAndWidgetsGetFavoriteCodes() async throws {
    var copied: [(String, Bool)] = []
    let model = try seededModel { copied.append(($0, $1)) }
    #expect(await model.copyForShortcut("github", field: .password) == "GitHub")
    #expect(await model.copyForShortcut("Git", field: .username) == "GitHub")
    #expect(copied.map(\.0) == ["fake-password-1", "rhseung"])
    #expect(copied.map(\.1) == [true, false])
    #expect(await model.copyForShortcut("없는 항목", field: .password) == nil)
    let codes = model.favoriteCodes()
    #expect(codes.map(\.title) == ["GitHub"])
    #expect(codes.first?.uri.hasPrefix("otpauth://totp/") == true)
}

#if os(macOS)
@MainActor
@Test func attachesAScreenQrToTheMatchingLoginAndCopiesTheCode() throws {
    var copied: [(String, Bool)] = []
    let model = try seededModel { copied.append(($0, $1)) }
    try unlock(model)
    let screen = ScreenCodeModel(items: model)
    var findings = ScreenFindings()
    findings.otpLinks = ["otpauth://totp/AWS:root?secret=JBSWY3DPEHPK3PXP&issuer=AWS"]
    findings.recoveryCodes = ["fake1-aaaa", "fake2-bbbb"]
    findings.recoveryCodesTitled = true
    findings.website = "console.aws.amazon.com"
    screen.load(findings)
    #expect(screen.phase == .choosing)
    #expect(screen.targetTitle == "AWS")
    screen.save()
    #expect(screen.phase == .saved("AWS"))
    #expect(model.detail?.title == "AWS")
    #expect(model.detail?.fields.contains { $0.kind == "totp" } == true)
    #expect(model.detail?.fields.contains { $0.kind == "recovery-codes" } == true)
    #expect(copied.last?.1 == true)
    #expect(copied.last?.0.count == 6)
}

@MainActor
@Test func screenWithoutCodesSaysSo() throws {
    let screen = ScreenCodeModel(items: try seededModel())
    screen.load(ScreenFindings())
    #expect(screen.phase == .empty)
}

@MainActor
@Test func screenTextArrivingLaterKeepsThePickedLogin() throws {
    let model = try seededModel()
    let screen = ScreenCodeModel(items: model)
    var findings = ScreenFindings()
    findings.otpLinks = ["otpauth://totp/nobody?secret=JBSWY3DPEHPK3PXP"]
    screen.load(findings, isReadingText: true)
    #expect(screen.phase == .choosing)
    #expect(screen.target == nil)
    findings.website = "console.aws.amazon.com"
    findings.setupKeys = ["JBSWY3DPEHPK3PXP"]
    findings.recoveryCodes = ["fake1-aaaa", "fake2-bbbb"]
    screen.load(findings, isReadingText: true)
    #expect(screen.codes.count == 1)
    #expect(screen.targetTitle == "AWS")
    #expect(!screen.keepsRecoveryCodes)
    screen.pick(nil)
    screen.load(findings)
    #expect(screen.target == nil)
}

@MainActor
@Test func screenTextArrivingAfterSavingFillsTheWebsiteAndOffersCodes() throws {
    let model = try seededModel()
    try unlock(model)
    let screen = ScreenCodeModel(items: model)
    var findings = ScreenFindings()
    findings.otpLinks = ["otpauth://totp/Example:me?secret=JBSWY3DPEHPK3PXP&issuer=Example"]
    screen.load(findings, isReadingText: true)
    screen.save()
    #expect(screen.phase == .saved("Example"))
    findings.website = "example.com"
    findings.recoveryCodes = ["fake1-aaaa", "fake2-bbbb"]
    findings.recoveryCodesTitled = true
    screen.load(findings)
    #expect(screen.phase == .saved("Example"))
    #expect(model.detail?.fields.first { $0.id == "website" }?.value == "example.com")
    #expect(savedRecoveryCodes(model) == 0)
    #expect(screen.offersRecoveryCodes)
    screen.addRecoveryCodes()
    #expect(!screen.offersRecoveryCodes)
    #expect(savedRecoveryCodes(model) == 2)
}

@MainActor
@Test func screenTextArrivingAfterLockingChangesNothing() throws {
    let model = try seededModel()
    try unlock(model)
    let screen = ScreenCodeModel(items: model)
    var findings = ScreenFindings()
    findings.otpLinks = ["otpauth://totp/Example:me?secret=JBSWY3DPEHPK3PXP&issuer=Example"]
    screen.load(findings, isReadingText: true)
    screen.save()
    try model.engine.lock()
    model.lockDown()
    findings.website = "example.com"
    findings.recoveryCodes = ["fake1-aaaa", "fake2-bbbb"]
    findings.recoveryCodesTitled = true
    screen.load(findings)
    screen.addRecoveryCodes()
    #expect(screen.offersRecoveryCodes)
    #expect(model.items.isEmpty)
    #expect(model.detail == nil)
}

@MainActor
private func unlock(_ model: ItemsModel) throws {
    _ = try model.engine.createAccount(rootKey: Data(repeating: 7, count: 32), account: "acct")
}

@MainActor
private func savedRecoveryCodes(_ model: ItemsModel) -> Int {
    guard let field = model.detail?.fields.first(where: { $0.kind == "recovery-codes" }) else { return 0 }
    model.revealed = [:]
    model.toggleReveal(field)
    return model.recoveryCodes(field).count
}
#endif
