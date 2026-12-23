import SwiftUI
import VaultKit
import VaultUI

struct ItemEditor: View {
    @Bindable var model: ItemsModel

    // 취소하면 draft가 nil이 되는데, 사라지는 중인 칸들이 그 뒤에도 바인딩을 읽는다. Binding($model.draft)로 강제로 풀면
    // 그때 앱이 멈추므로 마지막 값을 들고 있는 바인딩을 쓴다.
    var body: some View {
        if let current = model.draft {
            let draft = Binding(get: { model.draft ?? current }, set: { model.draft = $0 })
            VStack(alignment: .leading, spacing: Tokens.Space.sectionGap) {
                EditorTextBox("제목", text: draft.title, font: Tokens.Fonts.itemTitle)
                fields(draft, section: nil)
                ForEach(draft.wrappedValue.sections) { section in
                    VStack(alignment: .leading, spacing: Tokens.Space.groupGap) {
                        SectionHeader(
                            section: draft.sections.element(id: section.id, fallback: section),
                            move: { model.moveSection(section.id, by: $0) },
                            remove: { model.removeSection(section.id) },
                            missing: model.missingFields.filter { $0.section == section.id },
                            fill: { model.addField($0) },
                            add: { model.addField($0, section: section.id) }
                        )
                        fields(draft, section: section.id)
                    }
                }
                HStack(spacing: Tokens.Space.grid * 2) {
                    AddFieldMenu(missing: model.missingFields, fill: { model.addField($0) }, add: { model.addField($0) })
                    Button("섹션 추가") { model.addSection() }
                        .buttonStyle(.capsule())
                }
                EditorTextBox("태그", text: draft.tags, font: Tokens.Fonts.body)
            }
        }
    }

    @ViewBuilder
    private func fields(_ draft: Binding<ItemDraft>, section: String?) -> some View {
        let rows = draft.wrappedValue.fields(in: section)
        if !rows.isEmpty {
            FieldGroup {
                ForEach(rows) { field in
                    EditableFieldRow(
                        field: draft.fields.element(id: field.id, fallback: field),
                        sections: draft.wrappedValue.sections,
                        actions: FieldRowActions(
                            move: { model.moveField(field.id, by: $0) },
                            moveTo: { model.moveField(field.id, toSection: $0) },
                            remove: { model.removeField(field.id) }
                        )
                    )
                }
            }
        }
    }
}

private struct EditorTextBox: View {
    let placeholder: String
    @Binding var text: String
    let font: Token.Font

    init(_ placeholder: String, text: Binding<String>, font: Token.Font) {
        self.placeholder = placeholder
        _text = text
        self.font = font
    }

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: Tokens.Radius.field, style: .continuous)
        TextField(placeholder, text: $text)
            .textFieldStyle(.plain)
            .tokenFont(font)
            .padding(.horizontal, Tokens.Space.grid * 3)
            .frame(height: 40)
            .background(.token(Tokens.Colors.card), in: shape)
            .overlay(shape.strokeBorder(.token(Tokens.Colors.separator)))
    }
}

private struct SectionHeader: View {
    @Binding var section: SectionDraft
    let move: (Int) -> Void
    let remove: () -> Void
    let missing: [FieldInfo]
    let fill: (FieldInfo) -> Void
    let add: (NewFieldKind) -> Void

    var body: some View {
        HStack(spacing: Tokens.Space.grid * 2) {
            TextField("섹션 이름", text: $section.label)
                .textFieldStyle(.plain)
                .tokenFont(Tokens.Fonts.group)
                .foregroundStyle(.token(Tokens.Colors.textSecondary))
            AddFieldMenu(missing: missing, fill: fill, add: add)
            Menu {
                Button("위로") { move(-1) }
                Button("아래로") { move(1) }
                Divider()
                Button("섹션 지우기", role: .destructive, action: remove)
            } label: {
                Image(systemName: "ellipsis")
                    .accessibilityLabel("섹션 메뉴")
            }
            .menuStyle(.button)
            .menuIndicator(.hidden)
            .buttonStyle(.icon)
            .fixedSize()
        }
        .padding(.horizontal, Tokens.Space.grid)
    }
}

private struct AddFieldMenu: View {
    let missing: [FieldInfo]
    let fill: (FieldInfo) -> Void
    let add: (NewFieldKind) -> Void

    var body: some View {
        Menu {
            ForEach(missing, id: \.id) { field in
                Button(field.label.ko) { fill(field) }
            }
            if !missing.isEmpty { Divider() }
            ForEach(NewFieldKind.allCases) { kind in
                Button(kind.title) { add(kind) }
            }
        } label: {
            Label("칸 추가", systemImage: "plus")
        }
        .menuStyle(.button)
        .menuIndicator(.hidden)
        .buttonStyle(.capsule(.plain))
        .fixedSize()
    }
}

extension Binding {
    // 지운 칸도 사라지는 동안 바인딩을 읽는다. 위치로 읽으면 배열 끝을 넘어 멈추므로 id로 찾고 없으면 마지막 값을 준다.
    func element<E: Identifiable>(id: E.ID, fallback: E) -> Binding<E> where Value == [E] {
        Binding<E>(
            get: { wrappedValue.first { $0.id == id } ?? fallback },
            set: { new in
                if let index = wrappedValue.firstIndex(where: { $0.id == id }) { wrappedValue[index] = new }
            }
        )
    }
}
