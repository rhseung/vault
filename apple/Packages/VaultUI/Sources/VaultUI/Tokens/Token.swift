public enum Token {
    public struct Color: Sendable, Equatable {
        public let light: String
        public let dark: String

        public init(light: String, dark: String) {
            self.light = light
            self.dark = dark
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
