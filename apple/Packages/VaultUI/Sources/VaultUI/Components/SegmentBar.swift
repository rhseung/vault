import SwiftUI

// 몇 개 중 하나를 고르는 캡슐 묶음. 고른 칸만 카드 색으로 띄운다.
public struct SegmentBar<Value: Hashable>: View {
    @Binding private var selection: Value
    private let options: [(value: Value, title: String)]

    public init(selection: Binding<Value>, options: [(Value, String)]) {
        _selection = selection
        self.options = options.map { (value: $0.0, title: $0.1) }
    }

    public var body: some View {
        HStack(spacing: 2) {
            ForEach(options.indices, id: \.self) { index in
                let option = options[index]
                let chosen = selection == option.value
                Button {
                    selection = option.value
                } label: {
                    Text(option.title)
                        .lineLimit(1)
                        .fixedSize()
                        .tokenFont(chosen ? Tokens.Fonts.bodyStrong : Tokens.Fonts.body)
                        .foregroundStyle(.token(chosen ? Tokens.Colors.text : Tokens.Colors.textSecondary))
                        .padding(.horizontal, Tokens.Space.grid * 2.5)
                        .frame(height: 22)
                        .background(chosen ? AnyShapeStyle(.surface(Tokens.Colors.card)) : AnyShapeStyle(.clear), in: Capsule())
                        .contentShape(Capsule())
                }
                .buttonStyle(.plain)
                .accessibilityAddTraits(chosen ? .isSelected : [])
            }
        }
        .padding(2)
        .background(.surface(Tokens.Colors.fill), in: Capsule())
        .fixedSize()
    }
}
