import SwiftUI

// 비밀번호를 소리 내 읽거나 다른 기기에 옮겨 칠 때 쓴다.
// 글자마다 번호를 붙이고, 숫자와 기호는 색으로 가른다.
public struct LargeType: View {
    private let characters: [Character]
    private let columns: Int

    public init(_ text: String, columns: Int = 8) {
        self.characters = Array(text)
        self.columns = max(columns, 1)
    }

    public var body: some View {
        let cell = Tokens.Size.largeTypeCell
        Grid(horizontalSpacing: 2, verticalSpacing: 6) {
            ForEach(Array(stride(from: 0, to: characters.count, by: columns)), id: \.self) { start in
                GridRow {
                    ForEach(start..<min(start + columns, characters.count), id: \.self) { index in
                        VStack(spacing: 2) {
                            Text(String(characters[index]))
                                .tokenFont(Tokens.Fonts.largeType)
                                .foregroundStyle(.token(Self.color(of: characters[index])))
                            Text("\(index + 1)")
                                .tokenFont(Tokens.Fonts.label)
                                .monospacedDigit()
                                .foregroundStyle(.surface(Tokens.Colors.textTertiary))
                        }
                        .frame(width: cell, height: cell * 1.5)
                        .background(
                            index.isMultiple(of: 2) ? AnyShapeStyle(.surface(Tokens.Colors.fill)) : AnyShapeStyle(.clear),
                            in: RoundedRectangle(cornerRadius: Tokens.Radius.field)
                        )
                    }
                }
            }
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(String(characters))
    }

    static func color(of character: Character) -> Token.Color {
        if character.isNumber { return Tokens.Colors.accentText }
        if character.isLetter { return Tokens.Colors.text }
        return Tokens.Colors.warning
    }
}
