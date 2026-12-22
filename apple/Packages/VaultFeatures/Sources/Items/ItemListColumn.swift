#if os(macOS)
import SwiftUI
import VaultKit
import VaultUI

struct ItemListToolbar: View {
    @Bindable var model: ItemsModel
    let staticRendering: Bool
    @FocusState private var searching: Bool

    var body: some View {
        HStack(spacing: Tokens.Space.grid * 2) {
            searchField
            if staticRendering {
                Image(systemName: "plus")
                    .foregroundStyle(.token(Tokens.Colors.textSecondary))
                    .frame(width: Tokens.Size.control, height: Tokens.Size.control)
                    .accessibilityHidden(true)
            } else {
                NewItemMenu(model: model)
            }
        }
        .frame(width: ItemListColumn.width - Tokens.Space.listPadding * 2)
    }

    private var searchField: some View {
        HStack(spacing: Tokens.Space.groupGap) {
            Image(systemName: "magnifyingglass")
                .foregroundStyle(.token(Tokens.Colors.textTertiary))
                .accessibilityHidden(true)
            if staticRendering {
                Text("검색")
                    .foregroundStyle(.token(Tokens.Colors.textTertiary))
                    .frame(maxWidth: .infinity, alignment: .leading)
            } else {
                TextField("검색", text: $model.query)
                    .textFieldStyle(.plain)
                    .focused($searching)
            }
            Text(verbatim: "⌘F")
                .tokenFont(Tokens.Fonts.secondary)
                .foregroundStyle(.token(Tokens.Colors.textTertiary))
                .accessibilityHidden(true)
        }
        .tokenFont(Tokens.Fonts.body)
        .padding(.horizontal, Tokens.Space.grid * 2.5)
        .frame(height: Tokens.Size.control)
        .background(.token(Tokens.Colors.fill), in: Capsule())
        .background {
            Button("검색") { searching = true }
                .keyboardShortcut("f", modifiers: .command)
                .hidden()
        }
    }
}

struct ItemListColumn: View {
    static let width: CGFloat = 256
    @Bindable var model: ItemsModel
    let staticRendering: Bool

    var body: some View {
        Group {
            if staticRendering {
                VStack(spacing: 0) {
                    rows
                    Spacer(minLength: 0)
                }
            } else {
                ScrollView {
                    rows.padding(.bottom, Tokens.Space.listPadding)
                }
            }
        }
        .padding(.horizontal, Tokens.Space.listPadding)
        .padding(.top, Tokens.Space.listPadding)
    }

    private var rows: some View {
        LazyVStack(spacing: Tokens.Space.listGap) {
            ForEach(model.items) { item in
                Button {
                    model.selection = item.id
                } label: {
                    let selected = model.selection == item.id
                    ListRow(item.title.isEmpty ? "제목 없음" : item.title, subtitle: item.subtitle, selected: selected) {
                        ItemIcon(type: item.type, title: item.title, color: item.color, site: item.site)
                    }
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
            }
        }
    }
}

struct NewItemMenu: View {
    let model: ItemsModel

    var body: some View {
        Menu {
            ForEach(VaultEngine.itemTypes, id: \.id) { type in
                Button(type.name.ko) {
                    model.create(type: type.id, title: "")
                }
            }
        } label: {
            Image(systemName: "plus")
                .accessibilityLabel("새 항목")
        }
        .menuStyle(.button)
        .menuIndicator(.hidden)
        .buttonStyle(IconButtonStyle(filled: true))
        .fixedSize()
    }
}
#endif
