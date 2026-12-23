import SwiftUI

public struct FieldRow<Value: View, Actions: View>: View {
    private let label: String
    private let highlighted: Bool
    private let value: Value
    private let actions: Actions

    public init(
        _ label: String,
        highlighted: Bool = false,
        @ViewBuilder value: () -> Value,
        @ViewBuilder actions: () -> Actions
    ) {
        self.label = label
        self.highlighted = highlighted
        self.value = value()
        self.actions = actions()
    }

    public var body: some View {
        HStack(spacing: Tokens.Space.rowTrailing) {
            VStack(alignment: .leading, spacing: Tokens.Space.rowLabelGap) {
                Text(label)
                    .tokenFont(Tokens.Fonts.label)
                    .foregroundStyle(.surface(highlighted ? Tokens.Colors.accentText : Tokens.Colors.textTertiary))
                value
                    .tokenFont(Tokens.Fonts.body)
                    .foregroundStyle(.token(Tokens.Colors.text))
                    .lineLimit(1)
                    .truncationMode(.middle)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .accessibilityElement(children: .combine)
            HStack(spacing: Tokens.Space.rowActionGap) {
                actions
            }
        }
        .padding(.leading, Tokens.Space.rowLeading)
        .padding(.trailing, Tokens.Space.rowTrailing)
        .padding(.vertical, Tokens.Space.rowVertical)
        .frame(minHeight: Tokens.Space.row)
    }
}

extension FieldRow where Actions == EmptyView {
    public init(_ label: String, highlighted: Bool = false, @ViewBuilder value: () -> Value) {
        self.init(label, highlighted: highlighted, value: value) { EmptyView() }
    }
}

extension FieldRow where Value == Text {
    public init(_ label: String, text: String, @ViewBuilder actions: () -> Actions) {
        self.init(label, value: { Text(text) }, actions: actions)
    }
}

public struct FieldGroup<Content: View>: View {
    private let title: String?
    private let content: Content

    public init(_ title: String? = nil, @ViewBuilder content: () -> Content) {
        self.title = title
        self.content = content()
    }

    public var body: some View {
        // 줄이 없으면 제목과 테두리만 남은 빈 카드가 보이므로 통째로 그리지 않는다.
        Group(subviews: content) { rows in
            if !rows.isEmpty {
                VStack(alignment: .leading, spacing: Tokens.Space.groupGap) {
                    if let title {
                        Text(title)
                            .tokenFont(Tokens.Fonts.group)
                            .foregroundStyle(.token(Tokens.Colors.textSecondary))
                            .padding(.horizontal, Tokens.Space.grid)
                            .accessibilityAddTraits(.isHeader)
                    }
                    VStack(spacing: 0) {
                        ForEach(rows) { row in
                            row
                            if row.id != rows.last?.id {
                                Hairline()
                            }
                        }
                    }
                    .cardSurface()
                }
            }
        }
    }
}
