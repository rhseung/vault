import ImageIO
import SwiftUI

#if os(macOS)
import AppKit
#endif

public struct ItemIcon: View {
    public enum Size: Sendable {
        case list
        case header

        var side: Double {
            switch self {
            case .list: Tokens.Size.listIcon
            case .header: Tokens.Size.headerIcon
            }
        }

        var radius: Double {
            switch self {
            case .list: Tokens.Radius.listIcon
            case .header: Tokens.Radius.headerIcon
            }
        }

        var glyph: Double {
            switch self {
            case .list: 12
            case .header: 18
            }
        }
    }

    private enum Face {
        case letter(String)
        case symbol(String)
        case emoji(String)
        case art(SiteIconArt)

        var isChosen: Bool {
            switch self {
            case .emoji, .art: true
            case .letter, .symbol: false
            }
        }
    }

    private let face: Face
    private let color: String?
    private let size: Size
    private let site: String?
    @Environment(\.siteIcons) private var siteIcons
    @Environment(\.onGlass) private var onGlass
    @State private var loaded: SiteIconArt?

    // icon은 항목에 고른 아이콘(emoji:, app:, image:)이다. 못 그리면 사이트와 타입 아이콘으로 내려간다.
    @MainActor
    public init(type: String, title: String, color: String? = nil, site: String? = nil, icon: String? = nil, size: Size = .list) {
        let letter = title.isEmpty ? "?" : String(title.prefix(1)).uppercased()
        self.face = icon.flatMap(Self.chosen) ?? (type == "login" ? .letter(letter) : .symbol(Self.systemImage(type)))
        self.color = color
        // 이 기기에 없는 앱은 App Store 아이콘을 사이트 아이콘처럼 받아 온다.
        self.site = icon.flatMap { $0.hasPrefix("app:") && Self.chosen($0) == nil ? $0 : nil } ?? site
        self.size = size
    }

    public init(symbol: String, color: String? = nil, size: Size = .list) {
        self.face = .symbol(symbol)
        self.color = color
        self.site = nil
        self.size = size
    }

    private var swatch: ItemSwatch {
        if let color, let swatch = ItemSwatch.all.first(where: { $0.id == color }) {
            return swatch
        }
        return .sage
    }

    private var faceBackground: SwiftUI.Color {
        onGlass ? SwiftUI.Color(swatch.glyph).opacity(GlassWash.itemIcon) : SwiftUI.Color(swatch.background)
    }

    // 모양은 아이콘이 직접 그린다. 부르는 쪽이 따로 자르면 화면마다 반경이 달라진다.
    public var body: some View {
        let shape = RoundedRectangle(cornerRadius: size.radius, style: .continuous)
        Group {
            if case .art(let art) = face {
                siteFace(art, shape: shape)
            } else if case .emoji(let emoji) = face {
                Text(emoji)
                    .font(.system(size: size.side * 0.62))
                    .frame(width: size.side, height: size.side)
                    .background(faceBackground, in: shape)
            } else if let art = loaded ?? site.flatMap(siteIcons.cached) {
                siteFace(art, shape: shape)
            } else {
                glyphFace.background(faceBackground, in: shape)
            }
        }
        .frame(width: size.side, height: size.side)
        .task(id: site) {
            guard !face.isChosen, let site, siteIcons.cached(site) == nil else { return }
            loaded = await siteIcons.load(site)
        }
        .accessibilityHidden(true)
    }

    private var glyphFace: some View {
        Group {
            switch face {
            case .letter(let letter):
                if size == .list {
                    Text(letter).tokenFont(Tokens.Fonts.bodyStrong)
                } else {
                    Text(letter).font(.system(size: 17, weight: .semibold))
                }
            case .symbol(let name):
                Image(systemName: name)
                    .font(.system(size: size.glyph, weight: .medium))
                    .accessibilityHidden(true)
            case .emoji, .art:
                EmptyView()
            }
        }
        .foregroundStyle(.token(swatch.glyph))
        .frame(width: size.side, height: size.side)
    }

    // 꽉 찬 아이콘은 모양에 맞춰 자르고, 투명한 파비콘은 같은 모양의 바탕 위에 줄여 얹는다.
    @ViewBuilder
    private func siteFace(_ art: SiteIconArt, shape: RoundedRectangle) -> some View {
        let image = Image(decorative: art.image, scale: 1).resizable().interpolation(.high).accessibilityHidden(true)
        if art.fullBleed {
            image.frame(width: size.side, height: size.side).clipShape(shape)
        } else {
            image
                .frame(width: size.side * 0.7, height: size.side * 0.7)
                .frame(width: size.side, height: size.side)
                .background(SwiftUI.Color(Tokens.Colors.siteIconBackground).opacity(onGlass ? GlassWash.siteIcon : 1), in: shape)
                .overlay(shape.strokeBorder(.surface(Tokens.Colors.separator), lineWidth: 0.5))
        }
    }

    // 목록은 줄마다 init을 자주 다시 부르므로 그림을 매번 풀지 않는다.
    @MainActor private static var chosenFaces: [String: Face?] = [:]

    @MainActor private static func chosen(_ icon: String) -> Face? {
        if let face = chosenFaces[icon] { return face }
        let face = makeFace(icon)
        chosenFaces[icon] = face
        return face
    }

    private static func makeFace(_ icon: String) -> Face? {
        guard let colon = icon.firstIndex(of: ":") else { return nil }
        let value = String(icon[icon.index(after: colon)...])
        switch icon[..<colon] {
        case "emoji": return value.isEmpty ? nil : .emoji(value)
        case "image": return Data(base64Encoded: value).flatMap(Self.decode).map { .art(SiteIconArt(image: $0, fullBleed: true)) }
        case "app": return appIcon(value).map { .art(SiteIconArt(image: $0, fullBleed: false)) }
        default: return nil
        }
    }

    private static func decode(_ data: Data) -> CGImage? {
        guard let source = CGImageSourceCreateWithData(data as CFData, nil) else { return nil }
        return CGImageSourceCreateImageAtIndex(source, 0, nil)
    }

    // 앱 아이콘은 설치된 앱에서만 읽는다. 다른 기기에서는 사이트나 타입 아이콘으로 보인다.
    public static func appIcon(_ bundle: String) -> CGImage? {
        #if os(macOS)
        guard let url = NSWorkspace.shared.urlForApplication(withBundleIdentifier: bundle) else { return nil }
        var rect = CGRect(x: 0, y: 0, width: 128, height: 128)
        return NSWorkspace.shared.icon(forFile: url.path).cgImage(forProposedRect: &rect, context: nil, hints: nil)
        #else
        return nil
        #endif
    }

    private static let symbols: [String: String] = [
        "card": "creditcard",
        "bank-account": "building.columns",
        "identity": "person.text.rectangle",
        "resident-card": "person.text.rectangle",
        "passport": "book.closed",
        "drivers-license": "car",
        "api-token": "key",
        "ssh-key": "terminal",
        "database": "cylinder",
        "env-bundle": "curlybraces",
        "software-license": "seal",
        "wifi": "wifi",
    ]

    public static func systemImage(_ type: String) -> String {
        symbols[type] ?? "doc.text"
    }
}

public struct ItemSwatch: Identifiable, Equatable, Sendable {
    public let id: String?
    public let name: String
    public let background: Token.Color
    public let glyph: Token.Color

    public static let sage = ItemSwatch(id: nil, name: "세이지", background: Tokens.Colors.itemIcon, glyph: Tokens.Colors.itemIconGlyph)

    public static let all: [ItemSwatch] = [
        sage,
        ItemSwatch(id: "red", name: "빨강", background: Tokens.Colors.itemRed, glyph: Tokens.Colors.itemRedGlyph),
        ItemSwatch(id: "orange", name: "주황", background: Tokens.Colors.itemOrange, glyph: Tokens.Colors.itemOrangeGlyph),
        ItemSwatch(id: "yellow", name: "노랑", background: Tokens.Colors.itemYellow, glyph: Tokens.Colors.itemYellowGlyph),
        ItemSwatch(id: "green", name: "초록", background: Tokens.Colors.itemGreen, glyph: Tokens.Colors.itemGreenGlyph),
        ItemSwatch(id: "blue", name: "파랑", background: Tokens.Colors.itemBlue, glyph: Tokens.Colors.itemBlueGlyph),
        ItemSwatch(id: "indigo", name: "남색", background: Tokens.Colors.itemIndigo, glyph: Tokens.Colors.itemIndigoGlyph),
        ItemSwatch(id: "purple", name: "보라", background: Tokens.Colors.itemPurple, glyph: Tokens.Colors.itemPurpleGlyph),
    ]
}

public struct SiteIconArt: @unchecked Sendable {
    public let image: CGImage
    public let fullBleed: Bool

    public init(image: CGImage, fullBleed: Bool) {
        self.image = image
        self.fullBleed = fullBleed
    }
}

// 아이콘을 받는 일은 VaultKit이 하고, 디자인 시스템은 그림만 받는다. 앱 뿌리에서 넣어 준다.
public struct SiteIconLoader: Sendable {
    public var cached: @Sendable (String) -> SiteIconArt?
    public var load: @Sendable (String) async -> SiteIconArt?

    public init(
        cached: @escaping @Sendable (String) -> SiteIconArt?,
        load: @escaping @Sendable (String) async -> SiteIconArt?
    ) {
        self.cached = cached
        self.load = load
    }

    public static let none = SiteIconLoader(cached: { _ in nil }, load: { _ in nil })
}

extension EnvironmentValues {
    @Entry public var siteIcons: SiteIconLoader = .none
}
