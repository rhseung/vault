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
        .padding(.horizontal, Tokens.Space.listPadding)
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
        let shape = RoundedRectangle(cornerRadius: Tokens.Radius.panel, style: .continuous)
        VStack(spacing: 0) {
            HStack(spacing: 0) {
                titleLead
                    .frame(width: sidebarOpen.wrappedValue ? Tokens.Size.sidebar : nil, alignment: .leading)
                toolbar
                Spacer(minLength: 0)
            }
            .frame(height: Tokens.Size.titleRow)
            HStack(spacing: 0) {
                if sidebarOpen.wrappedValue {
                    sidebar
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
        .background {
            if opaque {
                SwiftUI.Color(colorScheme == .light ? Self.opaqueLight : Self.opaqueDark).ignoresSafeArea()
            } else {
                SwiftUI.Color(colorScheme == .light ? Self.tintLight : Self.tintDark).ignoresSafeArea()
            }
        }
        .animation(.snappy(duration: 0.25), value: sidebarOpen.wrappedValue)
        #if os(macOS)
        .containerBackground(colorScheme == .light ? .thinMaterial : .regularMaterial, for: .window)
        #endif
    }

    private var titleLead: some View {
        HStack(spacing: 8) {
            if opaque {
                HStack(spacing: 8) {
                    ForEach(Self.lights, id: \.self) { color in
                        Circle().fill(SwiftUI.Color(color)).frame(width: 12, height: 12)
                    }
                }
                .padding(.leading, 18)
                .accessibilityHidden(true)
            } else {
                Spacer().frame(width: 78)
            }
            Button {
                sidebarOpen.wrappedValue.toggle()
            } label: {
                Label(sidebarOpen.wrappedValue ? "사이드바 닫기" : "사이드바 열기", systemImage: "sidebar.leading")
            }
            .buttonStyle(.icon)
            .keyboardShortcut("s", modifiers: [.command, .control])
            .padding(.leading, opaque ? 14 : 0)
        }
        .padding(.trailing, Tokens.Space.grid * 2)
    }

    private static let lights = [
        Token.Color(light: "#FF5F57", dark: "#FF5F57"), Token.Color(light: "#FEBC2E", dark: "#FEBC2E"),
        Token.Color(light: "#28C840", dark: "#28C840"),
    ]
    // Folio의 frameTint를 thinMaterial(라이트), regularMaterial(다크) 위에 얹은 값이다.
    private static let tintLight = Token.Color(light: "#FFFFFF66", dark: "#FFFFFF66")
    private static let tintDark = Token.Color(light: "#1B1A195C", dark: "#1B1A195C")
    private static let opaqueLight = Token.Color(light: "#E9E7E3", dark: "#E9E7E3")
    private static let opaqueDark = Token.Color(light: "#201F1D", dark: "#201F1D")
}

public struct SidebarSection: View {
    private let title: String

    public init(_ title: String) {
        self.title = title
    }

    public var body: some View {
        Text(title)
            .tokenFont(Tokens.Fonts.label)
            .foregroundStyle(.token(Tokens.Colors.textTertiary))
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
            tile
            Text(title)
                .tokenFont(selected ? Tokens.Fonts.bodyStrong : Tokens.Fonts.body)
                .foregroundStyle(.token(selected ? Tokens.Colors.accentText : Tokens.Colors.text))
            Spacer(minLength: 0)
            if let count {
                Text(count, format: .number)
                    .tokenFont(Tokens.Fonts.secondary)
                    .monospacedDigit()
                    .foregroundStyle(.token(selected ? Tokens.Colors.accentText : Tokens.Colors.textTertiary))
            }
        }
        .lineLimit(1)
        .padding(.horizontal, 6)
        .frame(height: Tokens.Size.sidebarRow)
        .background(
            selected ? AnyShapeStyle(.token(Tokens.Colors.sidebarSelection)) : AnyShapeStyle(.clear),
            in: RoundedRectangle(cornerRadius: Tokens.Radius.listItem, style: .continuous)
        )
        .contentShape(Rectangle())
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(selected ? .isSelected : [])
    }

    private var tile: some View {
        let color = SwiftUI.Color(tint)
        return Image(systemName: systemImage)
            .font(.system(size: 12, weight: .semibold))
            .foregroundStyle(.white)
            .frame(width: 22, height: 22)
            .background(
                LinearGradient(colors: [color.opacity(0.9), color], startPoint: .top, endPoint: .bottom),
                in: RoundedRectangle(cornerRadius: 6, style: .continuous)
            )
            .accessibilityHidden(true)
    }
}
