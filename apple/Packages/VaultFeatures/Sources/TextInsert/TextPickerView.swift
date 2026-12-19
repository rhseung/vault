import SwiftUI
import VaultUI

public struct InsertItem: Decodable, Identifiable, Equatable, Sendable {
    public let item: String
    public let title: String
    public let type: String
    public let fields: [InsertField]

    public var id: String { item }

    public init(item: String, title: String, type: String, fields: [InsertField]) {
        self.item = item
        self.title = title
        self.type = type
        self.fields = fields
    }
}

public struct InsertField: Decodable, Identifiable, Equatable, Sendable {
    public let id: String
    public let label: String
    public let concealed: Bool

    public init(id: String, label: String, concealed: Bool) {
        self.id = id
        self.label = label
        self.concealed = concealed
    }
}

// 항목을 고르면 그 항목의 칸이 나오고, 칸을 고르면 그 값을 넣는다. 값은 고른 뒤에만 꺼낸다.
public struct TextPickerView: View {
    private let items: [InsertItem]
    private let pick: @MainActor (String, String) -> Void
    private let cancel: @MainActor () -> Void
    private let staticRendering: Bool
    @State private var query = ""
    @State private var opened: InsertItem?

    public init(
        items: [InsertItem],
        opened: InsertItem? = nil,
        staticRendering: Bool = false,
        pick: @escaping @MainActor (String, String) -> Void,
        cancel: @escaping @MainActor () -> Void
    ) {
        self.items = items
        self.pick = pick
        self.cancel = cancel
        self.staticRendering = staticRendering
        _opened = State(initialValue: opened)
    }

    public var body: some View {
        VStack(alignment: .leading, spacing: Tokens.Space.sectionGap) {
            header
            if let opened {
                fields(of: opened)
            } else if !shown.isEmpty {
                ListSurface {
                    ForEach(shown) { item in
                        Button {
                            opened = item
                        } label: {
                            ListRow(item.title) {
                                MonogramIcon(
                                    String(item.title.prefix(1)).uppercased(),
                                    background: SwiftUI.Color(Tokens.Colors.fill),
                                    foreground: SwiftUI.Color(Tokens.Colors.textSecondary)
                                )
                            }
                            .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                    }
                }
            }
            Spacer(minLength: 0)
        }
        .padding(Tokens.Space.sectionGap)
        .frame(minWidth: 320, minHeight: 280)
        .background(.token(Tokens.Colors.background))
    }

    private var header: some View {
        HStack(spacing: Tokens.Space.grid * 2) {
            if let opened {
                Button {
                    self.opened = nil
                } label: {
                    Label("뒤로", systemImage: "chevron.left")
                }
                .buttonStyle(.icon)
                Text(opened.title)
                    .tokenFont(Tokens.Fonts.bodyStrong)
                    .foregroundStyle(.token(Tokens.Colors.text))
                    .frame(maxWidth: .infinity, alignment: .leading)
            } else {
                VaultGlyph()
                    .foregroundStyle(.token(Tokens.Colors.accentIcon))
                    .frame(width: 20, height: 20)
                if staticRendering {
                    // ImageRenderer는 AppKit 입력란을 그리지 못한다.
                    Text("검색")
                        .foregroundStyle(.token(Tokens.Colors.textTertiary))
                        .frame(maxWidth: .infinity, alignment: .leading)
                } else {
                    TextField("검색", text: $query)
                        .textFieldStyle(.plain)
                }
            }
            Button("취소", action: cancel)
                .buttonStyle(.capsule())
                .keyboardShortcut(.cancelAction)
        }
    }

    private func fields(of item: InsertItem) -> some View {
        ListSurface {
            ForEach(item.fields) { field in
                Button {
                    pick(item.item, field.id)
                } label: {
                    ListRow(field.label, subtitle: field.concealed ? String(repeating: "•", count: 10) : nil) {
                        Image(systemName: field.concealed ? "key.horizontal" : "character.cursor.ibeam")
                            .font(.system(size: 12, weight: .medium))
                            .foregroundStyle(.token(Tokens.Colors.textSecondary))
                            .frame(maxWidth: .infinity, maxHeight: .infinity)
                            .background(.token(Tokens.Colors.fill))
                            .accessibilityHidden(true)
                    }
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
            }
        }
    }

    private var shown: [InsertItem] {
        let text = query.trimmingCharacters(in: .whitespaces)
        guard !text.isEmpty else { return items }
        return items.filter { item in
            item.title.localizedCaseInsensitiveContains(text) || item.fields.contains { $0.label.localizedCaseInsensitiveContains(text) }
        }
    }
}
