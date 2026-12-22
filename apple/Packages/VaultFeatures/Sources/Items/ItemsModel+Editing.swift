import Foundation
import VaultKit

extension ItemsModel {
    func beginEditing() {
        guard let detail else { return }
        let values = (try? allConcealedValues()) ?? [:]
        draft = ItemDraft(
            title: detail.title,
            fields: detail.fields.map { field in
                let secret = values[field.id] ?? ""
                let value = field.isStructured ? field.text : field.concealed ? secret : field.value ?? ""
                return FieldDraft(
                    id: field.id,
                    label: field.label,
                    value: value,
                    original: value,
                    section: field.section,
                    concealed: field.concealed,
                    structured: field.isStructured
                )
            }
        )
    }

    func cancelEditing() {
        draft = nil
    }

    func addField(_ kind: NewFieldKind = .text) {
        var field = FieldDraft(
            id: UUID().uuidString,
            label: kind == .website ? "웹사이트" : "",
            value: "",
            original: "",
            section: nil,
            concealed: kind == .concealed,
            isNew: true
        )
        field.website = kind == .website
        draft?.fields.append(field)
    }

    func removeField(_ id: String) {
        guard var draft, let index = draft.fields.firstIndex(where: { $0.id == id }) else { return }
        let field = draft.fields.remove(at: index)
        if !field.isNew { draft.removed.append(field.id) }
        self.draft = draft
    }

    func saveEditing() {
        guard let draft, let detail else { return }
        perform {
            try ItemEditing.save(draft, over: detail, engine: engine, record: record)
            detachRemovedFiles(draft.removed, from: detail)
            self.draft = nil
            reload()
        }
    }
}

enum ItemEditing {
    @MainActor
    static func save(_ draft: ItemDraft, over detail: ItemDetail, engine: VaultEngine, record: @MainActor ([Data]) -> Void) throws {
        let existing = Dictionary(uniqueKeysWithValues: detail.fields.map { ($0.id, $0) })
        for id in draft.removed {
            record(try engine.run("item.remove-field", input: RemoveField(item: detail.id, field: id)).effects)
        }
        var values: [String: String] = [:]
        for field in draft.fields {
            if field.isNew {
                guard !field.label.isEmpty || !field.value.isEmpty else { continue }
                let input = AddField(
                    item: detail.id,
                    kind: field.website ? "url" : field.concealed ? "concealed" : "text",
                    label: field.label,
                    value: field.value,
                    concealed: field.concealed
                )
                record(try engine.run("item.add-field", input: input).effects)
                continue
            }
            guard let before = existing[field.id] else { continue }
            if field.label != before.label {
                record(try engine.run("item.edit-field", input: EditField(item: detail.id, field: field.id, label: field.label)).effects)
            }
            if !field.structured, field.value != field.original {
                values[field.id] = field.value
            }
        }
        let edit = Edit(id: detail.id, title: draft.title == detail.title ? nil : draft.title, fields: values)
        if edit.title != nil || !values.isEmpty {
            record(try engine.run("item.edit", input: edit).effects)
        }
    }

    private struct RemoveField: Encodable {
        let item: String
        let field: String
    }

    private struct AddField: Encodable {
        let item: String
        let kind: String
        let label: String
        let value: String
        let concealed: Bool
    }

    private struct EditField: Encodable {
        let item: String
        let field: String
        let label: String
    }

    private struct Edit: Encodable {
        let id: String
        let title: String?
        let fields: [String: String]
    }
}
