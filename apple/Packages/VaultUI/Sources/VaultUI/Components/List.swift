import SwiftUI

public struct ListSurface<Content: View>: View {
    private let content: Content

    public init(@ViewBuilder content: () -> Content) {
        self.content = content()
    }

    public var body: some View {
        Group(subviews: content) { rows in
            if !rows.isEmpty {
                VStack(spacing: Tokens.Space.listGap) { rows }
                    .padding(Tokens.Space.listPadding)
                    .cardSurface()
            }
        }
    }
}

public struct ListRow<Icon: View, Trailing: View>: View {
    private let title: String
    private let subtitle: String?
    private let selected: Bool
    private let icon: Icon
    private let trailing: Trailing

    public init(
        _ title: String,
        subtitle: String? = nil,
        selected: Bool = false,
        @ViewBuilder icon: () -> Icon,
        @ViewBuilder trailing: () -> Trailing
    ) {
        self.title = title
        self.subtitle = subtitle
        self.selected = selected
        self.icon = icon()
        self.trailing = trailing()
    }

    public var body: some View {
        HStack(spacing: Tokens.Space.listItemHorizontal + 2) {
            icon
                .frame(width: Tokens.Size.listIcon, height: Tokens.Size.listIcon)
                .clipShape(RoundedRectangle(cornerRadius: Tokens.Radius.listIcon, style: .continuous))
            VStack(alignment: .leading, spacing: 0) {
                Text(title)
                    .tokenFont(Tokens.Fonts.bodyStrong)
                    .foregroundStyle(.token(Tokens.Colors.text))
                if let subtitle, !subtitle.isEmpty, subtitle != title {
                    Text(subtitle)
                        .tokenFont(Tokens.Fonts.secondary)
                        .foregroundStyle(.token(Tokens.Colors.textSecondary))
                }
            }
            .lineLimit(1)
            .frame(maxWidth: .infinity, maxHeight: Tokens.Size.listIcon, alignment: .leading)
            trailing
        }
        .padding(Tokens.Space.listItemVertical)
        .listSelection(selected)
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(selected ? .isSelected : [])
    }
}

extension ListRow where Trailing == EmptyView {
    public init(_ title: String, subtitle: String? = nil, selected: Bool = false, @ViewBuilder icon: () -> Icon) {
        self.init(title, subtitle: subtitle, selected: selected, icon: icon) { EmptyView() }
    }
}

public struct MonogramIcon: View {
    private let text: String
    private let background: SwiftUI.Color
    private let foreground: SwiftUI.Color

    public init(_ text: String, background: SwiftUI.Color, foreground: SwiftUI.Color = .white) {
        self.text = text
        self.background = background
        self.foreground = foreground
    }

    public var body: some View {
        Text(text.prefix(1))
            .tokenFont(Tokens.Fonts.bodyStrong)
            .foregroundStyle(foreground)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .background(background)
            .accessibilityHidden(true)
    }
}

public struct MenuRow: View {
    private let title: String
    private let systemImage: String?
    private let trailing: String?

    public init(_ title: String, systemImage: String? = nil, trailing: String? = nil) {
        self.title = title
        self.systemImage = systemImage
        self.trailing = trailing
    }

    public var body: some View {
        HStack(spacing: Tokens.Space.listItemHorizontal) {
            if let systemImage {
                Image(systemName: systemImage)
                    .foregroundStyle(.token(Tokens.Colors.textSecondary))
                    .frame(width: 16)
                    .accessibilityHidden(true)
            }
            Text(title)
                .tokenFont(Tokens.Fonts.body)
                .foregroundStyle(.token(Tokens.Colors.text))
                .frame(maxWidth: .infinity, alignment: .leading)
            if let trailing {
                Text(trailing)
                    .tokenFont(Tokens.Fonts.secondary)
                    .foregroundStyle(.surface(Tokens.Colors.textTertiary))
            }
        }
        .lineLimit(1)
        .padding(.horizontal, Tokens.Space.listItemHorizontal)
        .frame(height: Tokens.Size.sidebarRow)
        .contentShape(RoundedRectangle(cornerRadius: Tokens.Radius.menuItem, style: .continuous))
    }
}

public struct MenuDivider: View {
    public init() {}

    public var body: some View {
        Hairline().padding(.horizontal, Tokens.Space.listItemHorizontal - 2)
    }
}

extension View {
    public func listSelection(_ selected: Bool) -> some View {
        background {
            if selected {
                RoundedRectangle(cornerRadius: Tokens.Radius.listItem, style: .continuous)
                    .fill(.surface(Tokens.Colors.listSelection))
                    .strokeBorder(.token(Tokens.Colors.listSelectionEdge), lineWidth: 1)
            }
        }
    }
}
