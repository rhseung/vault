import SwiftUI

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
        case image(Image)
    }

    private let face: Face
    private let color: String?
    private let size: Size

    public init(type: String, title: String, color: String? = nil, size: Size = .list, image: Image? = nil) {
        let letter = title.isEmpty ? "?" : String(title.prefix(1)).uppercased()
        if let image {
            self.face = .image(image)
        } else {
            self.face = type == "login" ? .letter(letter) : .symbol(Self.systemImage(type))
        }
        self.color = color
        self.size = size
    }

    public init(symbol: String, color: String? = nil, size: Size = .list) {
        self.face = .symbol(symbol)
        self.color = color
        self.size = size
    }

    private var swatch: ItemSwatch {
        if let color, let swatch = ItemSwatch.all.first(where: { $0.id == color }) {
            return swatch
        }
        return .sage
    }

    // 모양은 아이콘이 직접 그린다. 부르는 쪽이 따로 자르면 화면마다 반경이 달라진다.
    public var body: some View {
        if case .image(let image) = face {
            // 사이트 로고는 배경이 투명하거나 흰 경우가 많아 카드색 바탕에 얹고 가는 테두리로 칸을 지킨다.
            image
                .resizable()
                .interpolation(.high)
                .scaledToFit()
                .padding(size.side * 0.12)
                .frame(width: size.side, height: size.side)
                .background(.token(Tokens.Colors.card), in: RoundedRectangle(cornerRadius: size.radius, style: .continuous))
                .overlay(
                    RoundedRectangle(cornerRadius: size.radius, style: .continuous)
                        .strokeBorder(Color.token(Tokens.Colors.separator), lineWidth: 0.5)
                )
                .accessibilityHidden(true)
        } else {
            tile
        }
    }

    private var tile: some View {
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
            case .image:
                EmptyView()
            }
        }
        .foregroundStyle(.token(swatch.glyph))
        .frame(width: size.side, height: size.side)
        .background(.token(swatch.background), in: RoundedRectangle(cornerRadius: size.radius, style: .continuous))
        .accessibilityHidden(true)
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
