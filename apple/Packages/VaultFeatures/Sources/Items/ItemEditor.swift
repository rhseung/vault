#if os(macOS)
import SwiftUI
import VaultUI

struct ItemEditor: View {
    @Bindable var model: ItemsModel

    // 취소하면 draft가 nil이 되는데, 사라지는 중인 칸들이 그 뒤에도 바인딩을 읽는다. Binding($model.draft)로 강제로 풀면
    // 그때 앱이 멈추므로 마지막 값을 들고 있는 바인딩을 쓴다.
    var body: some View {
        if let current = model.draft {
            let draft = Binding(get: { model.draft ?? current }, set: { model.draft = $0 })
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
                    ForEach(draft.wrappedValue.fields) { field in
                        EditableFieldRow(field: draft.fields.element(id: field.id, fallback: field)) { model.removeField(field.id) }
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
