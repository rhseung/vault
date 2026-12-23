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
                .stroke(.surface(Tokens.Colors.fill), lineWidth: 2)
            Circle()
                .trim(from: 0, to: period > 0 ? max(0, min(1, remaining / period)) : 0)
                .stroke(.token(Self.tint(remaining: remaining)), style: StrokeStyle(lineWidth: 2, lineCap: .round))
                .rotationEffect(.degrees(-90))
        }
        .frame(width: size, height: size)
        .accessibilityHidden(true)
    }

    // 남은 시간이 줄수록 초록에서 주황, 빨강으로 이어서 옮겨 간다. 붙여 넣기 전에 코드가 바뀔 수 있다는 것을 미리 알린다.
    public static func tint(remaining: Double) -> Token.Color {
        switch remaining {
        case 10...: Tokens.Colors.countdownFresh
        case 5..<10: Tokens.Colors.countdownSoon.mixed(with: Tokens.Colors.countdownFresh, (remaining - 5) / 5)
        default: Tokens.Colors.countdownLate.mixed(with: Tokens.Colors.countdownSoon, max(0, remaining) / 5)
        }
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
