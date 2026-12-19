#if !os(watchOS)
import CoreGraphics
import Foundation
import Testing
import VaultCore
import VaultKit

@Test func recoveryKitIsOnePageAndItsKeyOpensTheSlot() throws {
    let root = Data(repeating: 3, count: 32)
    let kit = try Recovery.makeKit(rootKey: root, account: "acct")
    #expect(Recovery.check(kit.text) == .valid)
    #expect(Recovery.check(kit.qrPayload) == .valid)
    #expect(try openRecoverySlot(text: kit.text, account: "acct", slot: kit.slot) == root)

    let page = RecoveryKitPage(kit: kit, account: "acct", createdAt: Date(timeIntervalSince1970: 1_797_552_000))
    let pdf = try page.pdf()
    let provider = try #require(CGDataProvider(data: pdf as CFData))
    let document = try #require(CGPDFDocument(provider))
    #expect(document.numberOfPages == 1)

    let png = try page.png(scale: 2)
    #expect(!png.isEmpty)
    // PR 본문 스크린샷용. 테스트 키라 실제 비밀이 아니다.
    if let directory = ProcessInfo.processInfo.environment["VAULTUI_SNAPSHOTS"] {
        let folder = URL(fileURLWithPath: directory, isDirectory: true)
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        try png.write(to: folder.appendingPathComponent("recovery-kit.png"))
    }
}
#endif
