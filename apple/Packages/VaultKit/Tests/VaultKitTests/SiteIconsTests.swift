#if !os(watchOS)
import CoreGraphics
import Foundation
import Testing

@testable import VaultKit

private func square(_ side: Int, opaque: Bool) -> CGImage? {
    guard let space = CGColorSpace(name: CGColorSpace.sRGB),
        let context = CGContext(
            data: nil,
            width: side,
            height: side,
            bitsPerComponent: 8,
            bytesPerRow: 0,
            space: space,
            bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
        )
    else { return nil }
    context.setFillColor(CGColor(srgbRed: 0.1, green: 0.4, blue: 0.3, alpha: 1))
    if opaque {
        context.fill(CGRect(x: 0, y: 0, width: side, height: side))
    } else {
        context.fillEllipse(in: CGRect(x: side / 4, y: side / 4, width: side / 2, height: side / 2))
    }
    return context.makeImage()
}

@Test func fullSquareIconsFillTheTileAndSmallFaviconsDoNot() throws {
    let touch = try #require(SiteIcons.normalize(try #require(square(180, opaque: true))))
    #expect(touch.fullBleed)
    #expect(touch.image.width == SiteIcons.side)
    let round = try #require(SiteIcons.normalize(try #require(square(180, opaque: false))))
    #expect(!round.fullBleed)
    let tiny = try #require(SiteIcons.normalize(try #require(square(16, opaque: true))))
    #expect(!tiny.fullBleed)
    #expect(tiny.image.width == 16)
}

@Test func pngRoundTripKeepsTheIcon() throws {
    let image = try #require(square(64, opaque: true))
    let data = try #require(SiteIcons.png(image))
    #expect(SiteIcons.decode(data)?.width == 64)
}
#endif
