#if !os(watchOS)
import CoreGraphics
import CoreImage
import CoreImage.CIFilterBuiltins
import CoreText
import Foundation
import ImageIO
import UniformTypeIdentifiers
import VaultCore

public enum RecoveryKitError: Error, Equatable {
    case render
}

// 인쇄용 복구 키트 한 장. 앱 화면에는 복구 키를 다시 보여 주지 않으므로 이 페이지가 키를 보는 유일한 곳이다.
public struct RecoveryKitPage: Sendable {
    public static let pageSize = CGSize(width: 595, height: 842)

    let text: String
    let qrPayload: String
    let account: String
    let createdAt: Date

    public init(kit: RecoveryKit, account: String, createdAt: Date) {
        text = kit.text
        qrPayload = kit.qrPayload
        self.account = account
        self.createdAt = createdAt
    }

    public func pdf() throws -> Data {
        let data = NSMutableData()
        var box = CGRect(origin: .zero, size: Self.pageSize)
        guard let consumer = CGDataConsumer(data: data as CFMutableData),
            let context = CGContext(consumer: consumer, mediaBox: &box, nil)
        else { throw RecoveryKitError.render }
        context.beginPDFPage(nil)
        try draw(in: context)
        context.endPDFPage()
        context.closePDF()
        return data as Data
    }

    public func png(scale: CGFloat) throws -> Data {
        let width = Int(Self.pageSize.width * scale)
        let height = Int(Self.pageSize.height * scale)
        guard let space = CGColorSpace(name: CGColorSpace.sRGB),
            let context = CGContext(
                data: nil,
                width: width,
                height: height,
                bitsPerComponent: 8,
                bytesPerRow: 0,
                space: space,
                bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
            )
        else { throw RecoveryKitError.render }
        context.setFillColor(CGColor(gray: 1, alpha: 1))
        context.fill(CGRect(x: 0, y: 0, width: width, height: height))
        context.scaleBy(x: scale, y: scale)
        try draw(in: context)
        let data = NSMutableData()
        guard let image = context.makeImage(),
            let destination = CGImageDestinationCreateWithData(data as CFMutableData, UTType.png.identifier as CFString, 1, nil)
        else { throw RecoveryKitError.render }
        CGImageDestinationAddImage(destination, image, nil)
        guard CGImageDestinationFinalize(destination) else { throw RecoveryKitError.render }
        return data as Data
    }

    // MARK: Drawing

    private static let margin: CGFloat = 56
    private static let ink = CGColor(gray: 0.08, alpha: 1)
    private static let secondary = CGColor(gray: 0.45, alpha: 1)
    private static let accent = CGColor(srgbRed: 0x1F / 255, green: 0x7A / 255, blue: 0x63 / 255, alpha: 1)

    private func draw(in context: CGContext) throws {
        let margin = Self.margin
        var top = Self.pageSize.height - margin

        context.setFillColor(Self.accent)
        context.fill(CGRect(x: margin, y: top - 4, width: 32, height: 4))
        top -= 44
        Self.text("Vault 복구 키트", font: Self.font(26, bold: true), color: Self.ink, at: CGPoint(x: margin, y: top), in: context)

        top -= 48
        for (label, value) in [("만든 날", Self.dateText(createdAt)), ("계정", account)] {
            Self.text(label, font: Self.font(11), color: Self.secondary, at: CGPoint(x: margin, y: top), in: context)
            Self.text(value, font: Self.font(13), color: Self.ink, at: CGPoint(x: margin + 72, y: top), in: context)
            top -= 22
        }

        top -= 40
        Self.text("복구 키", font: Self.font(11), color: Self.secondary, at: CGPoint(x: margin, y: top), in: context)
        top -= 36
        let groups = text.split(separator: "-").map(String.init)
        let keyFont = Self.font(20, bold: true, tabular: true)
        for row in [Array(groups.prefix(7)), Array(groups.dropFirst(7))] {
            var x = margin
            for group in row {
                Self.text(group, font: keyFont, color: Self.ink, at: CGPoint(x: x, y: top), in: context)
                x += 68
            }
            top -= 34
        }

        top -= 28
        let qrSide: CGFloat = 176
        let qr = try Self.qrImage(qrPayload)
        context.interpolationQuality = .none
        context.draw(qr, in: CGRect(x: margin - 8, y: top - qrSide, width: qrSide, height: qrSide))
    }

    private static func dateText(_ date: Date) -> String {
        let formatter = DateFormatter()
        formatter.locale = Locale(identifier: "ko_KR")
        formatter.dateStyle = .long
        formatter.timeStyle = .none
        return formatter.string(from: date)
    }

    private static func font(_ size: CGFloat, bold: Bool = false, tabular: Bool = false) -> CTFont {
        let font =
            CTFontCreateUIFontForLanguage(bold ? .emphasizedSystem : .system, size, nil)
            ?? CTFontCreateWithName("Helvetica" as CFString, size, nil)
        guard tabular else { return font }
        let descriptor = CTFontDescriptorCreateCopyWithFeature(
            CTFontCopyFontDescriptor(font),
            kNumberSpacingType as CFNumber,
            kMonospacedNumbersSelector as CFNumber
        )
        return CTFontCreateWithFontDescriptor(descriptor, size, nil)
    }

    private static func text(_ string: String, font: CTFont, color: CGColor, at point: CGPoint, in context: CGContext) {
        let attributes: [NSAttributedString.Key: Any] = [
            NSAttributedString.Key(kCTFontAttributeName as String): font,
            NSAttributedString.Key(kCTForegroundColorAttributeName as String): color,
        ]
        let line = CTLineCreateWithAttributedString(NSAttributedString(string: string, attributes: attributes))
        context.textPosition = point
        CTLineDraw(line, context)
    }

    private static func qrImage(_ payload: String) throws -> CGImage {
        let filter = CIFilter.qrCodeGenerator()
        filter.message = Data(payload.utf8)
        filter.correctionLevel = "M"
        guard let output = filter.outputImage,
            let image = CIContext().createCGImage(output, from: output.extent)
        else { throw RecoveryKitError.render }
        return image
    }
}

// 복구 키로 루트 키를 되찾아 iCloud 키체인에 다시 넣는다. 그다음은 평소처럼 KeyBundle을 연다.
public enum Recovery {
    public static func check(_ text: String) -> RecoveryKeyCheck {
        checkRecoveryKey(text: text)
    }

    public static func isValid(_ text: String) -> Bool {
        check(text) == .valid
    }

    // 복구 슬롯이 없는 백업은 iCloud 키체인의 루트 키로만 열린다.
    public static func backupHasSlot(_ bytes: Data) throws -> Bool {
        try inspectBackup(bytes: bytes).hasRecoverySlot
    }

    public static func makeKit(rootKey: Data, account: String) throws -> RecoveryKit {
        try newRecoveryKit(rootKey: rootKey, account: account)
    }

    @discardableResult
    public static func restore(key: String, account: String, slot: Data, store: RootKeyStore = .init()) throws -> Data {
        let root = try openRecoverySlot(text: key, account: account, slot: slot)
        try store.save(root)
        return root
    }
}
#endif
