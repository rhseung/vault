import SwiftUI

public struct CountdownRing: View {
    private let remaining: Double
    private let period: Double
    private let size: Double

    public init(remaining: Double, period: Double, size: Double = 16) {
        self.remaining = remaining
        self.period = period
        self.size = size
    }

    public var body: some View {
        ZStack {
            Circle()
                .stroke(.token(Tokens.Colors.fill), lineWidth: 2)
            Circle()
                .trim(from: 0, to: period > 0 ? max(0, min(1, remaining / period)) : 0)
                .stroke(.token(tint), style: StrokeStyle(lineWidth: 2, lineCap: .round))
                .rotationEffect(.degrees(-90))
        }
        .frame(width: size, height: size)
        .accessibilityHidden(true)
    }

    // 5초 이하로 남으면 붙여 넣기 전에 바뀔 수 있어 색으로 알린다.
    private var tint: Token.Color {
        remaining <= 5 ? Tokens.Colors.warning : Tokens.Colors.accent
    }
}

public enum OneTimeCodeFormat {
    public static func grouped(_ code: String) -> String {
        guard code.count >= 6, code.count.isMultiple(of: 2) || code.count.isMultiple(of: 3) else { return code }
        let size = code.count.isMultiple(of: 3) ? 3 : code.count / 2
        var out = ""
        for (index, character) in code.enumerated() {
            if index > 0, index.isMultiple(of: size) { out.append(" ") }
            out.append(character)
        }
        return out
    }
}
