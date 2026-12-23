#if !os(watchOS)
import SwiftUI

public struct SidebarColumn<Content: View>: View {
    private let content: Content

    public init(@ViewBuilder content: () -> Content) {
        self.content = content()
    }

    public var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            content
        }
        .padding(.horizontal, Tokens.Size.panelInset)
        .frame(width: Tokens.Size.sidebar, alignment: .topLeading)
        .frame(maxHeight: .infinity, alignment: .top)
    }
}

// Folio처럼 창 전체가 반투명 유리 한 장이다. 위 줄과 사이드바는 유리 위에 바로 놓이고, 본문은 유리가 사방을 감싸는 종이 판 하나다.
public struct GlassWindow<Sidebar: View, Toolbar: View, Content: View>: View {
    private let opaque: Bool
    private let sidebarOpen: Binding<Bool>
    private let sidebar: Sidebar
    private let toolbar: Toolbar
    private let content: Content
    @Environment(\.colorScheme) private var colorScheme
    @State private var fullScreen = false

    // opaque는 스냅숏용이다. ImageRenderer는 창 재질과 창 버튼을 그리지 못해 불투명한 바탕과 그림으로 대신한다.
    public init(
        opaque: Bool = false,
        sidebarOpen: Binding<Bool>,
        @ViewBuilder sidebar: () -> Sidebar,
        @ViewBuilder toolbar: () -> Toolbar,
        @ViewBuilder content: () -> Content
    ) {
        self.opaque = opaque
        self.sidebarOpen = sidebarOpen
        self.sidebar = sidebar()
        self.toolbar = toolbar()
        self.content = content()
    }

    public var body: some View {
        let shape = RoundedRectangle(cornerRadius: Tokens.Radius.windowInner, style: .continuous)
        VStack(spacing: 0) {
            HStack(spacing: 0) {
                titleLead
                    .frame(width: sidebarOpen.wrappedValue ? Tokens.Size.sidebar : nil, alignment: .leading)
                toolbar.onGlass()
                Spacer(minLength: 0)
            }
            .frame(height: Tokens.Size.titleRow)
            HStack(spacing: 0) {
                if sidebarOpen.wrappedValue {
                    sidebar
                        .onGlass()
                        .transition(.move(edge: .leading).combined(with: .opacity))
                }
                content
                    .background(.token(Tokens.Colors.background), in: shape)
                    .clipShape(shape)
                    .overlay(shape.strokeBorder(.token(Tokens.Colors.sidebarEdge)))
                    .padding([.trailing, .bottom], Tokens.Size.panelInset)
                    .padding(.leading, sidebarOpen.wrappedValue ? 0 : Tokens.Size.panelInset)
            }
        }
        .ignoresSafeArea(.container, edges: .top)
        #if os(macOS)
        .background {
            if !opaque {
                TrafficLights(center: TitleRow.lights) { fullScreen = $0 }
            }
        }
        #endif
        .background {
            if opaque {
                SwiftUI.Color(colorScheme == .light ? WindowFrame.opaqueLight : WindowFrame.opaqueDark).ignoresSafeArea()
            } else {
                SwiftUI.Color(colorScheme == .light ? WindowFrame.tintLight : WindowFrame.tintDark).ignoresSafeArea()
            }
        }
        .animation(.snappy(duration: 0.25), value: sidebarOpen.wrappedValue)
        #if os(macOS)
        .containerBackground(colorScheme == .light ? .thinMaterial : .regularMaterial, for: .window)
        #endif
    }

    // 창 버튼의 중심은 창 왼쪽 끝과 위쪽 끝에서 같은 거리(줄의 가운데)에 두고, 사이드바 버튼은 그 뒤 Folio와 같은 자리에서 시작한다.
    private var titleLead: some View {
        ZStack(alignment: .leading) {
            if opaque {
                HStack(spacing: 8) {
                    ForEach(WindowFrame.lights.indices, id: \.self) { index in
                        Circle().fill(SwiftUI.Color(WindowFrame.lights[index])).frame(width: 12, height: 12)
                    }
                }
                .padding(.leading, TitleRow.lights - 6)
                .accessibilityHidden(true)
            }
            Button {
                sidebarOpen.wrappedValue.toggle()
            } label: {
                Label(sidebarOpen.wrappedValue ? "사이드바 닫기" : "사이드바 열기", systemImage: "sidebar.leading")
            }
            .buttonStyle(.toolbar)
            .toolbarGroup()
            .keyboardShortcut("s", modifiers: [.command, .control])
            .padding(.leading, fullScreen ? TitleRow.edge : TitleRow.lead)
        }
        .padding(.trailing, Tokens.Space.grid * 2)
    }
}

private enum TitleRow {
    static let lights = Tokens.Size.titleRow / 2
    static let lead: CGFloat = 92
    static let edge = (Tokens.Size.titleRow - ToolbarMetrics.button) / 2
}

private enum WindowFrame {
    static let lights = ["#FF5F57", "#FEBC2E", "#28C840"].map { Token.Color(light: $0, dark: $0) }
    // Folio의 frameTint를 thinMaterial(라이트), regularMaterial(다크) 위에 얹은 값이다.
    static let tintLight = Token.Color(light: "#FFFFFF66", dark: "#FFFFFF66")
    static let tintDark = Token.Color(light: "#1B1A195C", dark: "#1B1A195C")
    static let opaqueLight = Token.Color(light: "#E9E7E3", dark: "#E9E7E3")
    static let opaqueDark = Token.Color(light: "#201F1D", dark: "#201F1D")
}

public struct SidebarCard: View {
    private let title: String
    private let systemImage: String
    private let tint: Token.Color
    private let count: Int
    private let selected: Bool

    public init(_ title: String, systemImage: String, tint: Token.Color, count: Int, selected: Bool = false) {
        self.title = title
        self.systemImage = systemImage
        self.tint = tint
        self.count = count
        self.selected = selected
    }

    public var body: some View {
        let color = SwiftUI.Color(tint)
        let ink = selected ? SwiftUI.Color.white : color
        let shape = RoundedRectangle(cornerRadius: Tokens.Radius.sidebar, style: .continuous)
        VStack(alignment: .leading, spacing: 0) {
            HStack(alignment: .center) {
                Image(systemName: systemImage)
                    .symbolRenderingMode(.palette)
                    .foregroundStyle(ink, ink.opacity(0.42))
                    .font(.system(size: 18, weight: .medium))
                    .frame(width: 24, height: 24)
                    .accessibilityHidden(true)
                Spacer(minLength: 0)
                Text(count, format: .number)
                    .tokenFont(Tokens.Fonts.cardCount)
                    .monospacedDigit()
                    .fontDesign(.rounded)
                    .lineLimit(1)
                    .minimumScaleFactor(0.6)
                    .foregroundStyle(selected ? AnyShapeStyle(.white) : AnyShapeStyle(.token(Tokens.Colors.text)))
            }
            Spacer(minLength: 0)
            Text(title)
                .tokenFont(Tokens.Fonts.group)
                .foregroundStyle(selected ? AnyShapeStyle(.white) : AnyShapeStyle(.token(Tokens.Colors.textSecondary)))
                .lineLimit(1)
        }
        .padding(.vertical, 8)
        .padding(.horizontal, 10)
        .frame(maxWidth: .infinity, minHeight: 62, maxHeight: 62, alignment: .topLeading)
        .background {
            if selected {
                shape.fill(color.opacity(GlassWash.selectedCard))
            } else {
                shape.fill(.token(Tokens.Colors.sidebarCard))
                    .overlay(shape.strokeBorder(.token(Tokens.Colors.sidebarCardEdge)))
            }
        }
        .contentShape(shape)
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(selected ? .isSelected : [])
    }
}

public struct SidebarSection: View {
    private let title: String

    public init(_ title: String) {
        self.title = title
    }

    public var body: some View {
        Text(title)
            .tokenFont(Tokens.Fonts.label)
            .foregroundStyle(.surface(Tokens.Colors.textTertiary))
            .padding(EdgeInsets(top: 12, leading: Tokens.Space.listItemHorizontal, bottom: Tokens.Space.grid, trailing: 0))
            .accessibilityAddTraits(.isHeader)
    }
}

public struct SidebarRow: View {
    private let title: String
    private let systemImage: String
    private let tint: Token.Color
    private let count: Int?
    private let selected: Bool

    public static let fallbackTint = Token.Color(light: "#8A857C", dark: "#8A857C")

    public init(
        _ title: String,
        systemImage: String,
        tint: Token.Color = SidebarRow.fallbackTint,
        count: Int? = nil,
        selected: Bool = false
    ) {
        self.title = title
        self.systemImage = systemImage
        self.tint = tint
        self.count = count
        self.selected = selected
    }

    public var body: some View {
        HStack(spacing: Tokens.Space.listItemHorizontal) {
            glyph
            Text(title)
                .tokenFont(selected ? Tokens.Fonts.bodyStrong : Tokens.Fonts.body)
                .foregroundStyle(.token(selected ? Tokens.Colors.accentText : Tokens.Colors.text))
            Spacer(minLength: 0)
            if let count {
                Text(count, format: .number)
                    .tokenFont(Tokens.Fonts.secondary)
                    .monospacedDigit()
                    .foregroundStyle(.surface(selected ? Tokens.Colors.accentText : Tokens.Colors.textTertiary))
            }
        }
        .lineLimit(1)
        .padding(.horizontal, 6)
        .frame(height: Tokens.Size.sidebarRow)
        .background(
            selected ? AnyShapeStyle(.token(Tokens.Colors.sidebarSelection)) : AnyShapeStyle(.clear),
            in: RoundedRectangle(cornerRadius: Tokens.Radius.sidebar, style: .continuous)
        )
        .contentShape(Rectangle())
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(selected ? .isSelected : [])
    }

    private var glyph: some View {
        let color = SwiftUI.Color(tint)
        return Image(systemName: systemImage)
            .symbolRenderingMode(.palette)
            .foregroundStyle(color, color.opacity(0.42))
            .font(.system(size: 15, weight: .medium))
            .frame(width: 20, height: 20)
            .accessibilityHidden(true)
    }
}
#endif
