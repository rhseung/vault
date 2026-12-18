import SwiftUI

extension View {
    public func cardSurface(radius: Double = Tokens.Radius.card) -> some View {
        background(.token(Tokens.Colors.card), in: RoundedRectangle(cornerRadius: radius, style: .continuous))
            .clipShape(RoundedRectangle(cornerRadius: radius, style: .continuous))
            .overlay(RoundedRectangle(cornerRadius: radius, style: .continuous).strokeBorder(.token(Tokens.Colors.separator)))
    }
}

struct Hairline: View {
    var body: some View {
        Rectangle()
            .fill(.token(Tokens.Colors.separator))
            .frame(height: 1)
            .accessibilityHidden(true)
    }
}
