#if os(macOS)
import CoreGraphics
import CoreImage
import CoreImage.CIFilterBuiltins
import CoreText
import Foundation
import Testing
@testable import VaultKit

@Test func findsTheOtpQrInAnImage() throws {
    let link = "otpauth://totp/GitHub:octo?secret=JBSWY3DPEHPK3PXP&issuer=GitHub"
    let filter = CIFilter.qrCodeGenerator()
    filter.message = Data(link.utf8)
    let output = try #require(filter.outputImage).transformed(by: CGAffineTransform(scaleX: 8, y: 8))
    let padded = output.composited(over: CIImage(color: .white).cropped(to: output.extent.insetBy(dx: -80, dy: -80)))
    let image = try #require(CIContext().createCGImage(padded, from: padded.extent))
    let findings = try ScreenScanner.readCodes([ScreenShot(image)])
    #expect(findings.otpLinks == [link])
}

@Test func setupKeysAreBase32() {
    #expect(ScreenScanner.setupKey(in: "jbsw y3dp ehpk 3pxp") == "JBSWY3DPEHPK3PXP")
    #expect(ScreenScanner.setupKey(in: "Use the code below") == nil)
    #expect(ScreenScanner.setupKey(in: "2345 6789 2345 6789") == nil)
    #expect(ScreenScanner.setupKey(in: "Keep this screen open") == nil)
    #expect(ScreenScanner.setupKey(in: "abcd efgh ijkl mnop") == "ABCDEFGHIJKLMNOP")
    #expect(ScreenScanner.setupKey(in: "JBSWYDPEHPKPXPAB") == "JBSWYDPEHPKPXPAB")
}

@Test func readsTheSiteFromTheAddressBar() {
    #expect(ScreenScanner.host(in: "github.com/settings/security") == "github.com")
    #expect(ScreenScanner.host(in: "https://accounts.google.com/signin") == "accounts.google.com")
    #expect(ScreenScanner.host(in: "Two-factor authentication") == nil)
    #expect(ScreenScanner.host(in: "v1.2") == nil)
}

@Test func setupKeyBecomesALink() throws {
    let link = try TwoFactor.link(forSetupKey: "JBSWY3DPEHPK3PXP", issuer: "Acme", account: nil)
    #expect(link == "otpauth://totp/Acme?secret=JBSWY3DPEHPK3PXP&issuer=Acme")
}

@Test func readsRecoveryCodesOnlyFromACodeList() throws {
    let codes = ["1a2b3-c4d5e", "6f7g8-h9j2k", "3m4n5-p6q7r", "8s9t2-u3v4w", "5x6y7-z8a9b"]
    let words = ["File", "Bookmarks", "Settings", "Documents", "Scan this QR code", "iPhone 17 Pro", "2026-12-23"]
    let setup = try ScreenScanner.readText([try textShot(words)])
    #expect(setup.recoveryCodes.isEmpty)
    #expect(setup.setupKeys.isEmpty)
    let page = try textShot(["Recovery codes"] + codes + words)
    let pageText = try ScreenScanner.recognize(page).map(\.text)
    let english = try ScreenScanner.readText([page])
    #expect(english.recoveryCodes.count == codes.count, "\(pageText)")
    #expect(english.recoveryCodesTitled)
    let koreanPage = try textShot(["복구 코드"] + codes)
    let koreanText = try ScreenScanner.recognize(koreanPage).map(\.text)
    let korean = try ScreenScanner.readText([koreanPage])
    #expect(korean.recoveryCodes.count == codes.count, "\(koreanText)")
    #expect(korean.recoveryCodesTitled)
    let untitled = try ScreenScanner.readText([try textShot(codes)])
    #expect(untitled.recoveryCodes.count == codes.count)
    #expect(!untitled.recoveryCodesTitled)
    let lone = try ScreenScanner.readText([try textShot(["복구 코드", "ab12c-de34f-gh56j"])])
    #expect(lone.recoveryCodes.count == 1)
    #expect(lone.recoveryCodesTitled)
}

private func textShot(_ lines: [String]) throws -> ScreenShot {
    let size = CGSize(width: 1600, height: 1200)
    let context = try #require(
        CGContext(
            data: nil,
            width: Int(size.width),
            height: Int(size.height),
            bitsPerComponent: 8,
            bytesPerRow: 0,
            space: CGColorSpaceCreateDeviceRGB(),
            bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
        )
    )
    context.setFillColor(CGColor(red: 1, green: 1, blue: 1, alpha: 1))
    context.fill(CGRect(origin: .zero, size: size))
    let font = try #require(CTFontCreateUIFontForLanguage(.system, 32, "ko" as CFString))
    for (row, text) in lines.enumerated() {
        let attributes = [kCTFontAttributeName: font] as CFDictionary
        let string = try #require(CFAttributedStringCreate(nil, text as CFString, attributes))
        context.textPosition = CGPoint(x: 400, y: size.height - 250 - CGFloat(row) * 60)
        CTLineDraw(CTLineCreateWithAttributedString(string), context)
    }
    return ScreenShot(try #require(context.makeImage()))
}
#endif
