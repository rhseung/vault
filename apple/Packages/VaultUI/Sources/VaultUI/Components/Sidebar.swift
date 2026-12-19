import SwiftUI

public struct FloatingSidebar<Content: View>: View {
    private let content: Content

    public init(@ViewBuilder content: () -> Content) {
        self.content = content()
    }

    public var body: some View {
        let shape = RoundedRectangle(cornerRadius: Tokens.Radius.sidebar, style: .continuous)
        VStack(alignment: .leading, spacing: 2) {
            content
        }
        .padding(.horizontal, Tokens.Space.listPadding)
        .frame(width: Tokens.Size.sidebar, alignment: .topLeading)
        .frame(maxHeight: .infinity, alignment: .top)
        .background {
            shape
                .fill(.token(Tokens.Colors.sidebar))
                .shadow(color: .black.opacity(0.05), radius: 9, y: 6)
                .shadow(color: .black.opacity(0.06), radius: 1.5, y: 1)
        }
        .overlay(shape.strokeBorder(.token(Tokens.Colors.sidebarEdge)))
        .padding(Tokens.Space.listItemHorizontal)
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
