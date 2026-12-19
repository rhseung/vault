import SwiftUI

#if canImport(AppKit)
import AppKit
#else
import UIKit
#endif

public struct VaultLogo: View {
    @Environment(\.colorScheme) private var colorScheme

    public init() {}

    public var body: some View {
        Group {
            if let image = Self.image(dark: colorScheme == .dark) {
                image.resizable().scaledToFit()
            }
        }
        .accessibilityLabel(Text(verbatim: "Vault"))
    }

    // 에셋 카탈로그는 swift test에서 컴파일되지 않아 스냅숏에 로고가 빠진다. 그래서 PNG를 그대로 싣고 읽는다.
    private static func image(dark: Bool) -> Image? {
        let name = dark ? "vault-logo-dark" : "vault-logo-light"
        guard let url = Bundle.module.url(forResource: name, withExtension: "png", subdirectory: "Brand") else { return nil }
        #if canImport(AppKit)
        return NSImage(contentsOf: url).map(Image.init(nsImage:))
        #else
        return UIImage(contentsOfFile: url.path).map(Image.init(uiImage:))
        #endif
    }
}
