public enum Token {
    public struct Color: Sendable, Equatable {
        public let light: String
        public let dark: String

        public init(light: String, dark: String) {
            self.light = light
            self.dark = dark
        }
    }
}
