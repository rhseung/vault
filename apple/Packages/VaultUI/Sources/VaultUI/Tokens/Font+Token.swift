import CoreText
import Foundation
import SwiftUI

enum PaperMono {
    // 앱 Info.plist에 글꼴을 적지 않아도 되도록 VaultUI가 처음 쓸 때 프로세스 범위로 등록한다.
    private static let registered: Bool = {
        guard let folder = Bundle.module.url(forResource: "Fonts", withExtension: nil),
            let urls = try? FileManager.default.contentsOfDirectory(at: folder, includingPropertiesForKeys: nil)
        else { return false }
        let fonts = urls.filter { $0.pathExtension == "ttf" }
        CTFontManagerRegisterFontURLs(fonts as CFArray, .process, true, nil)
        return true
    }()

    static func name(_ weight: Token.Font.Weight) -> String {
        _ = registered
        switch weight {
        case .regular: return "PaperMono-Regular"
        case .medium: return "PaperMono-Medium"
        case .semibold: return "PaperMono-SemiBold"
        case .bold: return "PaperMono-Bold"
        }
    }
}

extension Token.Font.Weight {
    var swiftUI: SwiftUI.Font.Weight {
        switch self {
        case .regular: .regular
        case .medium: .medium
        case .semibold: .semibold
        case .bold: .bold
        }
    }
}

extension SwiftUI.Font {
    public static func token(_ token: Token.Font) -> SwiftUI.Font {
        if token.mono {
            return .custom(PaperMono.name(token.weight), fixedSize: token.size)
        }
        let font = SwiftUI.Font.system(size: token.size, weight: token.weight.swiftUI)
        return token.tabular ? font.monospacedDigit() : font
    }
}

extension View {
    public func tokenFont(_ token: Token.Font) -> some View {
        font(.token(token))
    }
}
