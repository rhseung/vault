// cargo xtask gen이 catalog/design/tokens.toml에서 만든다. 손으로 고치지 않는다.

public enum Tokens {
    public enum Colors {
        public static let accent = Token.Color(light: "#1F7A63", dark: "#3FC49A")
        public static let accentIcon = Token.Color(light: "#1F8A6B", dark: "#3FC49A")
    }

    public enum Space {
        public static let listGap: Double = 4
        public static let listPadding: Double = 4
        public static let row: Double = 52
    }

    public enum Radius {
        public static let panel: Double = 14
        public static let row: Double = 10
    }
}
