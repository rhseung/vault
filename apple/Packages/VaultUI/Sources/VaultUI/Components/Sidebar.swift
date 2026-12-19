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

// Folio처럼 창 전체가 반투명 유리이고, 사이드바는 그 위에 바로 놓이며, 본문은 유리에 사방이 둘러싸인 판 하나다.
public struct GlassWindow<Sidebar: View, Content: View>: View {
    private let opaque: Bool
    private let sidebar: Sidebar
    private let content: Content
    @Environment(\.colorScheme) private var colorScheme

    // opaque는 스냅숏용이다. ImageRenderer는 창 재질을 그리지 못해 같은 색의 불투명한 바탕으로 대신한다.
    public init(opaque: Bool = false, @ViewBuilder sidebar: () -> Sidebar, @ViewBuilder content: () -> Content) {
        self.opaque = opaque
        self.sidebar = sidebar()
        self.content = content()
    }

    public static var inset: CGFloat { 6 }

    public var body: some View {
        let shape = RoundedRectangle(cornerRadius: Tokens.Radius.sidebar, style: .continuous)
        HStack(spacing: 0) {
            sidebar
            content
                .background(.token(Tokens.Colors.background), in: shape)
                .clipShape(shape)
                .overlay(shape.strokeBorder(.token(Tokens.Colors.sidebarEdge)))
                .padding([.top, .trailing, .bottom], Self.inset)
        }
        .ignoresSafeArea(.container, edges: .top)
        .background {
            if opaque {
                SwiftUI.Color(Tokens.Colors.sidebar).ignoresSafeArea()
            } else {
                SwiftUI.Color(Tokens.Colors.sidebar).opacity(0.45).ignoresSafeArea()
            }
        }
        #if os(macOS)
        .containerBackground(colorScheme == .light ? .thinMaterial : .regularMaterial, for: .window)
        #endif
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
            .foregroundStyle(.token(Tokens.Colors.textTertiary))
            .padding(EdgeInsets(top: 12, leading: Tokens.Space.listItemHorizontal, bottom: Tokens.Space.grid, trailing: 0))
            .accessibilityAddTraits(.isHeader)
    }
}

public struct SidebarRow: View {
    private let title: String
    private let systemImage: String
    private let count: Int?
    private let selected: Bool

    public init(_ title: String, systemImage: String, count: Int? = nil, selected: Bool = false) {
        self.title = title
        self.systemImage = systemImage
        self.count = count
        self.selected = selected
    }

    public var body: some View {
        HStack(spacing: Tokens.Space.listItemHorizontal) {
            Image(systemName: systemImage)
                .foregroundStyle(.token(Tokens.Colors.textSecondary))
                .frame(width: 16)
                .accessibilityHidden(true)
            Text(title)
                .tokenFont(Tokens.Fonts.body)
                .foregroundStyle(.token(Tokens.Colors.text))
            Spacer(minLength: 0)
            if let count {
                Text(count, format: .number)
                    .tokenFont(Tokens.Fonts.secondary)
                    .monospacedDigit()
                    .foregroundStyle(.token(Tokens.Colors.textTertiary))
            }
        }
        .lineLimit(1)
        .padding(.horizontal, Tokens.Space.listItemHorizontal)
        .frame(height: Tokens.Size.sidebarRow)
        .background(
            selected ? AnyShapeStyle(.token(Tokens.Colors.selection)) : AnyShapeStyle(.clear),
            in: RoundedRectangle(cornerRadius: Tokens.Radius.listIcon, style: .continuous)
        )
        .contentShape(Rectangle())
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(selected ? .isSelected : [])
    }
}
