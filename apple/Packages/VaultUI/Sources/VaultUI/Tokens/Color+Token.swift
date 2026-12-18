import SwiftUI

#if os(macOS)
import AppKit
#elseif os(iOS)
import UIKit
#endif

extension Token.Color {
    var lightRGBA: Token.RGBA { Token.RGBA(hex: light) ?? .clear }
    var darkRGBA: Token.RGBA { Token.RGBA(hex: dark) ?? .clear }
}

extension SwiftUI.Color {
    public init(_ token: Token.Color) {
        let light = token.lightRGBA
        let dark = token.darkRGBA
        #if os(macOS)
        self.init(
            nsColor: NSColor(name: nil) { appearance in
                let rgba = appearance.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua ? dark : light
                return NSColor(srgbRed: rgba.red, green: rgba.green, blue: rgba.blue, alpha: rgba.alpha)
            }
        )
        #elseif os(iOS)
        self.init(
            uiColor: UIColor { traits in
                let rgba = traits.userInterfaceStyle == .dark ? dark : light
                return UIColor(red: rgba.red, green: rgba.green, blue: rgba.blue, alpha: rgba.alpha)
            }
        )
        #else
        // watchOS는 항상 어두운 화면이다.
        self.init(.sRGB, red: dark.red, green: dark.green, blue: dark.blue, opacity: dark.alpha)
        #endif
    }
}

extension ShapeStyle where Self == SwiftUI.Color {
    public static func token(_ token: Token.Color) -> SwiftUI.Color {
        SwiftUI.Color(token)
    }
}
