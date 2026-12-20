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

        // RGB로 섞으면 초록과 주황 사이가 탁한 올리브가 되어, 색상환을 따라 노랑을 거쳐 가게 HSB로 섞는다.
        private static func mix(_ from: String, _ to: String, _ amount: Double) -> String {
            guard let from = RGBA(hex: from), let to = RGBA(hex: to) else { return from }
            let t = max(0, min(1, amount))
            let a = HSB(from)
            let b = HSB(to)
            var turn = b.hue - a.hue
            if turn > 0.5 { turn -= 1 }
            if turn < -0.5 { turn += 1 }
            let hue = (a.hue + turn * t + 1).truncatingRemainder(dividingBy: 1)
            return HSB(
                hue: hue,
                saturation: a.saturation + (b.saturation - a.saturation) * t,
                brightness: a.brightness + (b.brightness - a.brightness) * t,
                alpha: a.alpha + (b.alpha - a.alpha) * t
            ).rgba.hex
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

    struct HSB {
        let hue: Double
        let saturation: Double
        let brightness: Double
        let alpha: Double

        init(hue: Double, saturation: Double, brightness: Double, alpha: Double) {
            self.hue = hue
            self.saturation = saturation
            self.brightness = brightness
            self.alpha = alpha
        }

        init(_ color: RGBA) {
            let high = max(color.red, color.green, color.blue)
            let low = min(color.red, color.green, color.blue)
            let span = high - low
            var hue = 0.0
            if span > 0 {
                if high == color.red {
                    hue = ((color.green - color.blue) / span).truncatingRemainder(dividingBy: 6)
                } else if high == color.green {
                    hue = (color.blue - color.red) / span + 2
                } else {
                    hue = (color.red - color.green) / span + 4
                }
                hue = (hue / 6 + 1).truncatingRemainder(dividingBy: 1)
            }
            self.init(hue: hue, saturation: high > 0 ? span / high : 0, brightness: high, alpha: color.alpha)
        }

        var rgba: RGBA {
            let sector = hue * 6
            let chroma = brightness * saturation
            let x = chroma * (1 - abs(sector.truncatingRemainder(dividingBy: 2) - 1))
            let m = brightness - chroma
            let channels: [Double] =
                switch Int(sector) % 6 {
                case 0: [chroma, x, 0]
                case 1: [x, chroma, 0]
                case 2: [0, chroma, x]
                case 3: [0, x, chroma]
                case 4: [x, 0, chroma]
                default: [chroma, 0, x]
                }
            return RGBA(red: channels[0] + m, green: channels[1] + m, blue: channels[2] + m, alpha: alpha)
        }
    }
}
