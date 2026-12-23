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
                Image(systemName: model.filter == .trash ? "trash.slash" : "plus")
                    .font(.system(size: 15))
                    .foregroundStyle(.token(Tokens.Colors.text))
                    .frame(width: ToolbarMetrics.button)
                    .toolbarGroup()
                    .accessibilityHidden(true)
            } else if model.filter == .trash {
                EmptyTrashButton(model: model)
            } else {
                NewItemMenu(model: model)
            }
        }
        .frame(width: ItemListColumn.width - Tokens.Space.listPadding * 2)
    }

    private var searchField: some View {
        HStack(spacing: Tokens.Space.groupGap) {
            Image(systemName: "magnifyingglass")
                .foregroundStyle(.token(Tokens.Colors.textSecondary))
                .accessibilityHidden(true)
            if staticRendering {
                Text("검색")
                    .foregroundStyle(.token(Tokens.Colors.textSecondary))
                    .frame(maxWidth: .infinity, alignment: .leading)
            } else {
                TextField("검색", text: $model.query)
                    .textFieldStyle(.plain)
                    .focused($searching)
            }
            Text(verbatim: "⌘F")
                .tokenFont(Tokens.Fonts.secondary)
                .foregroundStyle(.surface(Tokens.Colors.textTertiary))
                .accessibilityHidden(true)
        }
        .tokenFont(Tokens.Fonts.body)
        .toolbarField()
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
        ScrollViewReader { proxy in
            PaneScroll(scrolls: !staticRendering) {
                rows.padding(.bottom, Tokens.Space.listPadding)
            }
            .focusable(!staticRendering)
            .focusEffectDisabled()
            .onMoveCommand { direction in
                switch direction {
                case .up: model.moveSelection(by: -1)
                case .down: model.moveSelection(by: 1)
                default: break
                }
            }
            .onChange(of: model.selection) { _, id in
                if let id { proxy.scrollTo(id) }
            }
        }
        .overlay {
            if model.items.isEmpty {
                Text(model.query.isEmpty ? "항목 없음" : "결과 없음")
                    .tokenFont(Tokens.Fonts.body)
                    .foregroundStyle(.token(Tokens.Colors.textTertiary))
            }
        }
        .padding(.horizontal, Tokens.Space.listPadding)
        .padding(.top, Tokens.Space.listPadding)
    }

    private var rows: some View {
        LazyVStack(spacing: Tokens.Space.listGap) {
            ForEach(model.items) { item in
                Button {
                    choose(item.id)
                } label: {
                    ListRow(item.title.isEmpty ? "제목 없음" : item.title, subtitle: item.subtitle, selected: isSelected(item.id)) {
                        ItemIcon(type: item.type, title: item.title, color: item.color, site: item.site, icon: item.icon)
                    } trailing: {
                        if item.twoFactor && !staticRendering {
                            TimelineView(.periodic(from: .now, by: 1)) { context in
                                ListCountdown(date: context.date)
                            }
                        } else if item.twoFactor {
                            ListCountdown(date: .now)
                        }
                    }
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .id(item.id)
                .modifier(ItemRowActions(model: model, item: item, enabled: !staticRendering))
            }
        }
    }

    private func isSelected(_ id: String) -> Bool {
        model.picked.isEmpty ? model.selection == id : model.picked.contains(id)
    }

    // Finder처럼 ⌘ 클릭은 하나씩 더하고 빼며, ⇧ 클릭은 지금 항목부터 범위로 고른다.
    private func choose(_ id: String) {
        let flags = NSEvent.modifierFlags
        if flags.contains(.command) {
            model.pick(id, mode: .toggle)
        } else if flags.contains(.shift) {
            model.pick(id, mode: .range)
        } else {
            model.selection = id
            model.picked = []
        }
    }
}

struct EmptyTrashButton: View {
    let model: ItemsModel
    @State private var confirming = false

    var body: some View {
        Button {
            confirming = true
        } label: {
            Image(systemName: "trash.slash")
                .accessibilityLabel("휴지통 비우기")
        }
        .buttonStyle(.toolbar)
        .fixedSize()
        .toolbarGroup()
        .disabled(model.trashCount == 0)
        .help("휴지통 비우기")
        .confirmationDialog("휴지통의 항목 \(model.trashCount)개를 영구 삭제할까요?", isPresented: $confirming) {
            Button("휴지통 비우기", role: .destructive) { model.emptyTrash() }
        }
    }
}

struct NewItemMenu: View {
    let model: ItemsModel
    @State private var importingWiFi = false

    var body: some View {
        Menu {
            ForEach(ItemsModel.newItemTypes, id: \.id) { type in
                Button(type.name.ko) {
                    model.create(type: type.id, title: "")
                }
            }
            Divider()
            Button("새 SSH 키 만들기") { model.generateSSHKey() }
            Button("화면에서 QR 찾기") { model.findCodesOnScreen() }
            Button("Mac에 저장된 Wi-Fi 가져오기…") { importingWiFi = true }
        } label: {
            Image(systemName: "plus")
                .accessibilityLabel("새 항목")
        }
        .menuStyle(.button)
        .menuIndicator(.hidden)
        .buttonStyle(.toolbar)
        .fixedSize()
        .toolbarGroup()
        .disabled(model.isEditing)
        .sheet(isPresented: $importingWiFi) {
            MacWiFiImport(model: model) { importingWiFi = false }
                .onGlass(false)
        }
    }
}
// 목록에서는 코드를 꺼내지 않고 남은 시간만 보인다. 대부분의 사이트가 30초 주기라 그 기준으로 그린다.
struct ListCountdown: View {
    let date: Date

    var body: some View {
        let period = 30.0
        let remaining = period - date.timeIntervalSince1970.truncatingRemainder(dividingBy: period)
        CountdownRing(remaining: remaining, period: period, size: 14)
    }
}
#endif
