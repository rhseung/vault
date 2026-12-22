#if os(macOS)
import SwiftUI
import VaultUI

struct ItemEditor: View {
    @Bindable var model: ItemsModel

    var body: some View {
        if let draft = Binding($model.draft) {
            VStack(alignment: .leading, spacing: Tokens.Space.sectionGap) {
                let shape = RoundedRectangle(cornerRadius: Tokens.Radius.field, style: .continuous)
                TextField("제목", text: draft.title)
                    .textFieldStyle(.plain)
                    .tokenFont(Tokens.Fonts.itemTitle)
                    .padding(.horizontal, Tokens.Space.grid * 3)
                    .frame(height: 40)
                    .background(.token(Tokens.Colors.card), in: shape)
                    .overlay(shape.strokeBorder(.token(Tokens.Colors.separator)))
                FieldGroup {
                    ForEach(draft.fields) { $field in
                        EditableFieldRow(field: $field) { model.removeField(field.id) }
                    }
                }
                Menu {
                    Button("텍스트") { model.addField(.text) }
                    Button("숨긴 값") { model.addField(.concealed) }
                    Button("웹사이트") { model.addField(.website) }
                } label: {
                    Label("칸 추가", systemImage: "plus")
                }
                .menuStyle(.button)
                .menuIndicator(.hidden)
                .buttonStyle(.capsule(.plain))
                .fixedSize()
            }
        }
    }
}

struct EditableFieldRow: View {
    @Binding var field: FieldDraft
    let remove: @MainActor () -> Void

    var body: some View {
        HStack(spacing: Tokens.Space.grid * 2) {
            TextField("이름", text: $field.label)
                .frame(width: 120)
            Group {
                if field.structured {
                    Text(field.value)
                        .foregroundStyle(.token(Tokens.Colors.textSecondary))
                        .lineLimit(1)
                } else if field.concealed {
                    SecureField("값", text: $field.value)
                } else if field.website {
                    TextField("https://", text: $field.value)
                } else {
                    TextField("값", text: $field.value)
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            Button(action: remove) {
                Image(systemName: "xmark")
            }
            .buttonStyle(.icon)
            .accessibilityLabel("칸 지우기")
        }
        .textFieldStyle(.roundedBorder)
        .tokenFont(Tokens.Fonts.body)
        .padding(.leading, Tokens.Space.rowLeading)
        .padding(.trailing, Tokens.Space.rowTrailing)
        .padding(.vertical, Tokens.Space.rowVertical)
    }
}
#endif
