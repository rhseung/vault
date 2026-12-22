#if os(macOS)
import CoreGraphics
import CoreImage
import CoreImage.CIFilterBuiltins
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
    let findings = try ScreenScanner.read(image)
    #expect(findings.otpLinks == [link])
}

@Test func setupKeysAreBase32() {
    #expect(ScreenScanner.setupKey(in: "jbsw y3dp ehpk 3pxp") == "JBSWY3DPEHPK3PXP")
    #expect(ScreenScanner.setupKey(in: "Use the code below") == nil)
    #expect(ScreenScanner.setupKey(in: "2345 6789 2345 6789") == nil)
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
#endif
