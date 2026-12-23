// cargo xtask gen이 catalog/design/tokens.toml에서 만든다. 손으로 고치지 않는다.

public enum Tokens {
    public enum Colors {
        public static let accent = Token.Color(light: "#1F7A63", dark: "#3FC49A")
        public static let accentIcon = Token.Color(light: "#1F8A6B", dark: "#3FC49A")
        public static let accentSoft = Token.Color(light: "#1F7A631A", dark: "#3FC49A24")
        public static let accentText = Token.Color(light: "#165C4A", dark: "#6FD8B2")
        public static let background = Token.Color(light: "#F4F3F0", dark: "#1A1917")
        public static let card = Token.Color(light: "#FFFFFF", dark: "#242321")
        public static let countdownFresh = Token.Color(light: "#1F9A6E", dark: "#3FC49A")
        public static let countdownLate = Token.Color(light: "#D9452B", dark: "#F2584A")
        public static let countdownSoon = Token.Color(light: "#E08A1E", dark: "#F0A85A")
        public static let danger = Token.Color(light: "#A3341A", dark: "#F28C70")
        public static let dangerSoft = Token.Color(light: "#FBE4DD", dark: "#F28C7024")
        public static let fill = Token.Color(light: "#EEECE7", dark: "#2F2D2A")
        public static let glass = Token.Color(light: "#FAF9F7B3", dark: "#242321CC")
        public static let glassAccent = Token.Color(light: "#0B6650D9", dark: "#3FC49AD9")
        public static let glassFill = Token.Color(light: "#28262214", dark: "#FFFFFF17")
        public static let glassSelection = Token.Color(light: "#FFFFFFA6", dark: "#00000059")
        public static let glassSeparator = Token.Color(light: "#2826221F", dark: "#FFFFFF17")
        public static let itemBlue = Token.Color(light: "#D7EDFD", dark: "#1F3340")
        public static let itemBlueGlyph = Token.Color(light: "#266186", dark: "#98CBF0")
        public static let itemGreen = Token.Color(light: "#DFEFDB", dark: "#273524")
        public static let itemGreenGlyph = Token.Color(light: "#406637", dark: "#ABD1A3")
        public static let itemIcon = Token.Color(light: "#E3ECE7", dark: "#2A332E")
        public static let itemIconGlyph = Token.Color(light: "#4A6154", dark: "#B4CABD")
        public static let itemIndigo = Token.Color(light: "#E3E8FF", dark: "#2B2F42")
        public static let itemIndigoGlyph = Token.Color(light: "#4D568A", dark: "#B5C1F5")
        public static let itemOrange = Token.Color(light: "#FBE5D6", dark: "#3E2C1F")
        public static let itemOrangeGlyph = Token.Color(light: "#7F4D28", dark: "#EBB896")
        public static let itemPurple = Token.Color(light: "#F3E3F7", dark: "#382B3B")
        public static let itemPurpleGlyph = Token.Color(light: "#704A78", dark: "#DAB5E3")
        public static let itemRed = Token.Color(light: "#FFE2DF", dark: "#402927")
        public static let itemRedGlyph = Token.Color(light: "#844642", dark: "#F1B2AC")
        public static let itemYellow = Token.Color(light: "#F2E9D2", dark: "#382F1B")
        public static let itemYellowGlyph = Token.Color(light: "#6F5717", dark: "#D8C28C")
        public static let listSelection = Token.Color(light: "#FFFFFF", dark: "#121110")
        public static let listSelectionEdge = Token.Color(light: "#2826221A", dark: "#FFFFFF0F")
        public static let onAccent = Token.Color(light: "#FFFFFF", dark: "#0B2E22")
        public static let outline = Token.Color(light: "#D6D2CA", dark: "#4A4741")
        public static let selection = Token.Color(light: "#28262212", dark: "#FFFFFF14")
        public static let separator = Token.Color(light: "#E3E0D9", dark: "#383632")
        public static let sidebar = Token.Color(light: "#ECEAE5EB", dark: "#2A2826EB")
        public static let sidebarCard = Token.Color(light: "#FFFFFF9E", dark: "#FFFFFF12")
        public static let sidebarCardEdge = Token.Color(light: "#2826220F", dark: "#FFFFFF0F")
        public static let sidebarEdge = Token.Color(light: "#28262214", dark: "#FFFFFF14")
        public static let sidebarSelection = Token.Color(light: "#1F7A6326", dark: "#3FC49A26")
        public static let siteIconBackground = Token.Color(light: "#FFFFFF", dark: "#E9E7E2")
        public static let success = Token.Color(light: "#1E7D4F", dark: "#5CCB91")
        public static let successSoft = Token.Color(light: "#E1F2E9", dark: "#5CCB9124")
        public static let text = Token.Color(light: "#1F1E1C", dark: "#F2F0EC")
        public static let textSecondary = Token.Color(light: "#5E5A54", dark: "#B5AFA6")
        public static let textTertiary = Token.Color(light: "#736E66", dark: "#938D84")
        public static let toast = Token.Color(light: "#FAF9F7F7", dark: "#2F2D2AF7")
        public static let warning = Token.Color(light: "#8A4B00", dark: "#F0A85A")
        public static let warningSoft = Token.Color(light: "#FBEBD6", dark: "#F0A85A24")
    }

    public enum Fonts {
        public static let body = Token.Font(size: 13, weight: .regular, tabular: false, mono: false)
        public static let bodyStrong = Token.Font(size: 13, weight: .semibold, tabular: false, mono: false)
        public static let cardCount = Token.Font(size: 20, weight: .bold, tabular: true, mono: false)
        public static let code = Token.Font(size: 12, weight: .regular, tabular: false, mono: true)
        public static let controlTouch = Token.Font(size: 17, weight: .regular, tabular: false, mono: false)
        public static let controlTouchStrong = Token.Font(size: 17, weight: .semibold, tabular: false, mono: false)
        public static let group = Token.Font(size: 12, weight: .semibold, tabular: false, mono: false)
        public static let itemTitle = Token.Font(size: 20, weight: .bold, tabular: false, mono: false)
        public static let label = Token.Font(size: 11, weight: .semibold, tabular: false, mono: false)
        public static let largeType = Token.Font(size: 32, weight: .medium, tabular: true, mono: false)
        public static let number = Token.Font(size: 17, weight: .regular, tabular: true, mono: false)
        public static let secondary = Token.Font(size: 12, weight: .regular, tabular: false, mono: false)
        public static let title = Token.Font(size: 22, weight: .bold, tabular: false, mono: false)
    }

    public enum Space {
        public static let grid: Double = 4
        public static let groupGap: Double = 6
        public static let listGap: Double = 4
        public static let listItemHorizontal: Double = 8
        public static let listItemVertical: Double = 7
        public static let listPadding: Double = 6
        public static let row: Double = 52
        public static let rowActionGap: Double = 2
        public static let rowLabelGap: Double = 2
        public static let rowLeading: Double = 14
        public static let rowTrailing: Double = 8
        public static let rowVertical: Double = 8
        public static let sectionGap: Double = 18
        public static let toolbar: Double = 44
    }

    public enum Size {
        public static let checkbox: Double = 16
        public static let control: Double = 28
        public static let controlTouch: Double = 44
        public static let headerIcon: Double = 40
        public static let largeTypeCell: Double = 40
        public static let listIcon: Double = 26
        public static let lockField: Double = 36
        public static let panel: Double = 360
        public static let panelInset: Double = 6
        public static let sidebar: Double = 224
        public static let sidebarRow: Double = 30
        public static let tag: Double = 20
        public static let titleRow: Double = 48
        public static let toast: Double = 36
        public static let windowHeight: Double = 620
        public static let windowMinHeight: Double = 480
        public static let windowMinWidth: Double = 720
        public static let windowWidth: Double = 960
    }

    public enum Radius {
        public static let card: Double = 12
        public static let checkbox: Double = 4
        public static let field: Double = 8
        public static let headerIcon: Double = 8
        public static let listIcon: Double = 5
        public static let listItem: Double = 12
        public static let menuItem: Double = 6
        public static let panel: Double = 14
        public static let sidebar: Double = 12
        public static let window: Double = 24
        public static let windowInner: Double = 18
    }
}
