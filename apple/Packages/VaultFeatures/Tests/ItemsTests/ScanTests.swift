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
