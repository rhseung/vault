#if os(macOS)
import SwiftUI
import VaultKit
import VaultUI

struct ItemDetailColumn: View {
    @Bindable var model: ItemsModel
    let staticRendering: Bool

    var body: some View {
        VStack(spacing: 0) {
            toolbar
                .padding(.horizontal, Tokens.Space.rowLeading)
                .frame(height: Tokens.Space.toolbar)
            if staticRendering {
                content
                Spacer(minLength: 0)
            } else {
                ScrollView { content }
            }
        }
    }

    @ViewBuilder private var content: some View {
        if model.draft != nil {
            ItemEditor(model: model)
                .padding(.horizontal, Tokens.Space.sectionGap)
                .padding(.bottom, Tokens.Space.sectionGap)
        } else if let detail = model.detail {
            ItemDetailView(model: model, detail: detail)
                .padding(.horizontal, Tokens.Space.sectionGap)
                .padding(.bottom, Tokens.Space.sectionGap)
        }
    }

    private var favoriteStyle: AnyShapeStyle {
        model.isFavorite
            ? AnyShapeStyle(SwiftUI.Color(Token.Color(light: "#F2A516", dark: "#F2A516")))
            : AnyShapeStyle(.token(Tokens.Colors.textSecondary))
    }

    @ViewBuilder private var toolbar: some View {
        HStack(spacing: Tokens.Space.grid * 2) {
            Spacer()
            if model.isEditing {
                Button("취소") { model.cancelEditing() }
                    .buttonStyle(.capsule())
                    .keyboardShortcut(.cancelAction)
                Button("저장") { model.saveEditing() }
                    .buttonStyle(.capsule(.primary))
                    .keyboardShortcut("s", modifiers: .command)
            } else if let detail = model.detail {
                if detail.trashedMs == nil {
                    Button {
                        model.toggleFavorite()
                    } label: {
                        Image(systemName: model.isFavorite ? "star.fill" : "star")
                            .foregroundStyle(favoriteStyle)
                    }
                    .buttonStyle(.capsule())
                    .accessibilityLabel(model.isFavorite ? "즐겨찾기 해제" : "즐겨찾기")
                    Button("편집") { model.beginEditing() }
                        .buttonStyle(.capsule())
                        .keyboardShortcut("e", modifiers: .command)
                } else {
                    Button("복원") { model.restore() }
                        .buttonStyle(.capsule())
                }
                if !staticRendering {
                    ItemActionsMenu(model: model, trashed: detail.trashedMs != nil)
                }
            }
        }
    }
}

struct ItemActionsMenu: View {
    let model: ItemsModel
    let trashed: Bool

    var body: some View {
        Menu {
            if trashed {
                Button("복원") { model.restore() }
                Button("영구 삭제", role: .destructive) { model.purge() }
            } else {
                Button("휴지통으로 옮기기", role: .destructive) { model.trash() }
            }
        } label: {
            Image(systemName: "ellipsis")
                .accessibilityLabel("더 보기")
        }
        .menuStyle(.button)
        .menuIndicator(.hidden)
        .buttonStyle(.icon)
        .fixedSize()
    }
}

struct ItemDetailView: View {
    let model: ItemsModel
    let detail: ItemDetail

    var body: some View {
        VStack(alignment: .leading, spacing: Tokens.Space.sectionGap) {
            HStack(spacing: Tokens.Space.listItemHorizontal + 4) {
                ItemIcon(type: detail.type, title: detail.title)
                    .frame(width: 40, height: 40)
                    .clipShape(RoundedRectangle(cornerRadius: Tokens.Radius.field, style: .continuous))
                VStack(alignment: .leading, spacing: 0) {
                    Text(detail.title.isEmpty ? "제목 없음" : detail.title)
                        .tokenFont(Tokens.Fonts.itemTitle)
                        .foregroundStyle(.token(Tokens.Colors.text))
                    if let website = detail.website {
                        Text(website)
                            .tokenFont(Tokens.Fonts.secondary)
                            .foregroundStyle(.token(Tokens.Colors.textSecondary))
                    }
                }
                .lineLimit(1)
            }
            ForEach(groups) { group in
                FieldGroup(group.title) {
                    ForEach(group.fields) { field in
                        DetailFieldRow(model: model, field: field)
                    }
                }
            }
            if !detail.tags.isEmpty {
                HStack(spacing: Tokens.Space.groupGap) {
                    ForEach(detail.tags, id: \.self) { Tag($0) }
                }
            }
        }
    }

    private var groups: [DetailGroup] {
        let visible = detail.fields.filter { !$0.text.isEmpty || $0.concealed }
        var result: [DetailGroup] = []
        let loose = visible.filter { $0.section == nil }
        if !loose.isEmpty { result.append(DetailGroup(id: "", title: nil, fields: loose)) }
        for section in detail.sections {
            let fields = visible.filter { $0.section == section.id }
            if !fields.isEmpty { result.append(DetailGroup(id: section.id, title: section.label, fields: fields)) }
        }
        return result
    }
}

struct DetailGroup: Identifiable {
    let id: String
    let title: String?
    let fields: [ItemDetail.Field]
}

struct DetailFieldRow: View {
    let model: ItemsModel
    let field: ItemDetail.Field

    var body: some View {
        if field.concealed {
            let shown = model.revealed[field.id]
            ConcealedFieldRow(label: field.label, value: shown, copy: { model.copy(field) }, toggle: { model.toggleReveal(field) })
        } else {
            CopyFieldRow(field.label, value: field.text) { model.copy(field) }
        }
    }
}

// 숨긴 값은 보기를 누를 때만 코어에서 꺼낸다. CopyFieldRow는 값을 미리 받아야 해서 따로 둔다.
struct ConcealedFieldRow: View {
    let label: String
    let value: String?
    let copy: @MainActor () -> Void
    let toggle: @MainActor () -> Void
    @State private var copied = false

    var body: some View {
        FieldRow(copied ? "복사됨" : label, highlighted: copied) {
            Text(value ?? String(repeating: "•", count: 10))
        } actions: {
            Button(action: toggle) {
                Image(systemName: value == nil ? "eye" : "eye.slash")
            }
            .buttonStyle(.icon)
            .accessibilityLabel(value == nil ? "보기" : "가리기")
        }
        .contentShape(Rectangle())
        .onTapGesture(perform: perform)
        .accessibilityAddTraits(.isButton)
        .accessibilityAction(named: "복사", perform)
    }

    private func perform() {
        copy()
        copied = true
        Task { @MainActor in
            try? await Task.sleep(for: .seconds(1.2))
            copied = false
        }
    }
}
#endif
