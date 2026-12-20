public enum Token {
    public struct Color: Sendable, Equatable {
        public let light: String
        public let dark: String

        public init(light: String, dark: String) {
            self.light = light
            self.dark = dark
        }

        public func mixed(with other: Color, _ amount: Double) -> Color {
            Color(light: Self.mix(light, other.light, amount), dark: Self.mix(dark, other.dark, amount))
        }

        private static func mix(_ from: String, _ to: String, _ amount: Double) -> String {
            guard let from = RGBA(hex: from), let to = RGBA(hex: to) else { return from }
            let t = max(0, min(1, amount))
            return RGBA(
                red: from.red + (to.red - from.red) * t,
                green: from.green + (to.green - from.green) * t,
                blue: from.blue + (to.blue - from.blue) * t,
                alpha: from.alpha + (to.alpha - from.alpha) * t
            ).hex
        }
    }

    public struct RGBA: Sendable, Equatable {
        public let red: Double
        public let green: Double
        public let blue: Double
        public let alpha: Double

        public init(red: Double, green: Double, blue: Double, alpha: Double) {
            self.red = red
            self.green = green
            self.blue = blue
            self.alpha = alpha
        }

        public static let clear = RGBA(red: 0, green: 0, blue: 0, alpha: 0)

        public var hex: String {
            let channels = alpha >= 1 ? [red, green, blue] : [red, green, blue, alpha]
            return "#" + channels.map { Self.byte($0) }.joined()
        }

        private static func byte(_ value: Double) -> String {
            let digits = String(Int((max(0, min(1, value)) * 255).rounded()), radix: 16, uppercase: true)
            return digits.count == 1 ? "0" + digits : digits
        }

        public init?(hex: String) {
            guard hex.first == "#" else { return nil }
            let digits = hex.dropFirst()
            guard digits.count == 6 || digits.count == 8, let value = UInt64(digits, radix: 16) else { return nil }
            let rgba = digits.count == 6 ? value << 8 | 0xFF : value
            self.init(
                red: Double(rgba >> 24 & 0xFF) / 255,
                green: Double(rgba >> 16 & 0xFF) / 255,
                blue: Double(rgba >> 8 & 0xFF) / 255,
                alpha: Double(rgba & 0xFF) / 255
            )
        }
    }

    public enum FontWeight: Sendable, Equatable {
        case regular, medium, semibold, bold
    }

    public struct Font: Sendable, Equatable {
        public let size: Double
        public let weight: FontWeight
        public let tabular: Bool
        public let mono: Bool

        public init(size: Double, weight: FontWeight, tabular: Bool, mono: Bool) {
            self.size = size
            self.weight = weight
            self.tabular = tabular
            self.mono = mono
        }
    }
}
