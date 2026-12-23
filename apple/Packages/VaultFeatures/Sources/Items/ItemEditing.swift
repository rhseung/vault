import Foundation
import VaultKit

extension ItemsModel {
    // 다시 확인할 칸이 있으면 그 값을 편집기에 꺼내기 전에 한 번 확인받는다.
    func beginEditing() {
        guard let detail else { return }
        if let guarded = detail.fields.first(where: { $0.reauth == true }) {
            reauthenticated(guarded, "\(detail.title) 편집") { [weak self] approved in self?.startEditing(detail, approved: approved) }
        } else {
            startEditing(detail, approved: false)
        }
    }

    private func startEditing(_ detail: ItemDetail, approved: Bool) {
        let values = (try? allConcealedValues(approved: approved)) ?? [:]
        let fields = detail.fields.map { field in
            let value = Self.draftValue(field, secret: values[field.id] ?? "")
            return FieldDraft(
                id: field.id,
                label: field.label,
                value: value,
                original: value,
                section: field.section,
                concealed: field.concealed,
                kind: field.kind,
                originalKind: field.kind,
                custom: field.custom,
                urlMatch: URLMatch(rawValue: field.urlMatch ?? "") ?? .domain,
                originalURLMatch: URLMatch(rawValue: field.urlMatch ?? "") ?? .domain,
                autosubmit: AutoSubmit(field.autosubmit),
                originalAutosubmit: AutoSubmit(field.autosubmit),
                reauth: field.reauth ?? false,
                originalReauth: field.reauth ?? false
            )
        }
        var draft = ItemDraft(
            title: detail.title,
            tags: detail.tags.joined(separator: ", "),
            originalTags: detail.tags,
            sections: detail.sections.map { SectionDraft(id: $0.id, label: $0.label, original: $0.label) },
            fields: fields
        )
        draft.originalLayout = draft.layout
        self.draft = draft
    }

    private static func draftValue(_ field: ItemDetail.Field, secret: String) -> String {
        switch field.kind {
        case "recovery-codes", "key-value": ""
        case "passkey", "file": field.text
        default: field.concealed ? secret : field.value ?? ""
        }
    }

    func cancelEditing() {
        if draft?.isNew == true {
            discardNewItem()
        } else {
            draft = nil
        }
    }

    func addField(_ kind: NewFieldKind = .text, section: String? = nil) {
        let field = FieldDraft(
            id: UUID().uuidString,
            label: kind == .website ? "웹사이트" : "",
            value: "",
            original: "",
            section: section,
            concealed: kind.concealed,
            kind: kind.rawValue,
            originalKind: kind.rawValue,
            isNew: true
        )
        draft?.fields.append(field)
    }

    func removeField(_ id: String) {
        guard var draft, let index = draft.fields.firstIndex(where: { $0.id == id }) else { return }
        let field = draft.fields.remove(at: index)
        if !field.isNew { draft.removed.append(field.id) }
        self.draft = draft
    }

    // 같은 섹션 안의 이웃과 자리를 바꾼다.
    func moveField(_ id: String, by offset: Int) {
        guard var draft, let index = draft.fields.firstIndex(where: { $0.id == id }) else { return }
        let section = draft.fields[index].section
        let siblings = draft.fields.indices.filter { draft.fields[$0].section == section }
        guard let position = siblings.firstIndex(of: index), siblings.indices.contains(position + offset) else { return }
        draft.fields.swapAt(index, siblings[position + offset])
        self.draft = draft
    }

    func moveField(_ id: String, toSection section: String?) {
        guard var draft, let index = draft.fields.firstIndex(where: { $0.id == id }) else { return }
        var field = draft.fields.remove(at: index)
        field.section = section
        draft.fields.append(field)
        self.draft = draft
    }

    func addSection() {
        draft?.sections.append(SectionDraft(id: "new-" + UUID().uuidString, label: "", original: "", isNew: true))
    }

    func removeSection(_ id: String) {
        guard var draft, let index = draft.sections.firstIndex(where: { $0.id == id }) else { return }
        let section = draft.sections.remove(at: index)
        for field in draft.fields(in: id) where !field.isNew {
            draft.removed.append(field.id)
        }
        draft.fields.removeAll { $0.section == id }
        if !section.isNew { draft.removedSections.append(id) }
        self.draft = draft
    }

    func moveSection(_ id: String, by offset: Int) {
        guard var draft, let index = draft.sections.firstIndex(where: { $0.id == id }),
            draft.sections.indices.contains(index + offset)
        else { return }
        draft.sections.swapAt(index, index + offset)
        self.draft = draft
    }

    func saveEditing() {
        guard let draft, let detail else { return }
        perform {
            try ItemEditing(item: detail.id, engine: engine, record: record).save(draft, over: detail)
            detachRemovedFiles(draft.removed, from: detail)
            self.draft = nil
            reload()
        }
    }
}

struct SaveProblem: Error {
    let message: String
}

@MainActor
struct ItemEditing {
    let item: String
    let engine: VaultEngine
    let record: @MainActor ([Data]) -> Void

    private func run(_ op: String, _ input: some Encodable) throws -> Data {
        let result = try engine.run(op, input: input)
        record(result.effects)
        return result.output
    }

    func save(_ draft: ItemDraft, over detail: ItemDetail) throws {
        try checkPasted(draft, type: detail.type)
        for id in draft.removed where detail.fields.contains(where: { $0.id == id }) {
            _ = try run("item.remove-field", RemoveField(item: item, field: id))
        }
        for id in draft.removedSections where detail.sections.contains(where: { $0.id == id }) {
            _ = try run("item.remove-section", RemoveSection(item: item, section: id))
        }
        let sections = try saveSections(draft)
        var values: [String: String] = [:]
        var placed = try saveTemplateFields(draft)
        for field in draft.fields where !field.isTemplate {
            let section = field.section.map { sections[$0] ?? $0 }
            if field.isNew {
                guard field.isKept else { continue }
                let input = AddField(
                    item: item,
                    kind: field.kind,
                    label: field.label,
                    value: field.value,
                    concealed: field.concealed,
                    reauth: field.reauth,
                    section: section
                )
                let output = try run("item.add-field", input)
                let added = (try? JSONDecoder().decode(AddedField.self, from: output))?.field
                placed[field.id] = added
                if let added, field.urlMatch != .domain || field.autosubmit != .usual {
                    var mode = EditField(item: item, field: added, label: nil, kind: nil, urlMatch: field.urlMatch.rawValue)
                    mode.autosubmit = field.autosubmit == .usual ? nil : field.autosubmit.rawValue
                    _ = try run("item.edit-field", mode)
                }
                continue
            }
            try saveExisting(field, before: detail.fields.first { $0.id == field.id }, values: &values)
        }
        let tags = draft.tagList == draft.originalTags ? nil : draft.tagList
        let edit = Edit(id: item, title: draft.title == detail.title ? nil : draft.title, tags: tags, fields: values)
        if edit.title != nil || edit.tags != nil || !values.isEmpty {
            _ = try run("item.edit", edit)
        }
        if draft.layout != draft.originalLayout {
            try arrange(draft, sections: sections, placed: placed)
        }
    }

    // 템플릿 칸은 item.edit로 넣어야 섹션과 순서를 템플릿에서 받는다.
    private func saveTemplateFields(_ draft: ItemDraft) throws -> [String: String] {
        let kept = draft.fields.filter { $0.isTemplate && $0.isKept }
        let plain = kept.filter { $0.editor != .paste }
        if !plain.isEmpty {
            let values = Dictionary(uniqueKeysWithValues: plain.map { ($0.id, $0.value) })
            _ = try run("item.edit", Edit(id: item, title: nil, tags: nil, fields: values))
        }
        for field in kept {
            if field.editor == .paste { record(try paste(field, into: item, of: engine)) }
            try saveSettings(field, label: field.templateLabel ?? "")
        }
        return Dictionary(uniqueKeysWithValues: kept.map { ($0.id, $0.id) })
    }

    private func saveSections(_ draft: ItemDraft) throws -> [String: String] {
        var created: [String: String] = [:]
        for section in draft.sections where draft.keeps(section) {
            if section.isNew && !section.isTemplate {
                let output = try run("item.add-section", AddSection(item: item, label: section.label.isEmpty ? "섹션" : section.label))
                created[section.id] = try JSONDecoder().decode(AddedSection.self, from: output).section
            } else if section.label != section.original {
                _ = try run("item.edit-section", EditSection(item: item, section: section.id, label: section.label))
            }
        }
        return created
    }

    private func saveExisting(_ field: FieldDraft, before: ItemDetail.Field?, values: inout [String: String]) throws {
        guard let before else { return }
        try saveSettings(field, label: before.label)
        guard field.value != field.original else { return }
        switch field.editor {
        case .paste: record(try paste(field, into: item, of: engine))
        case .readOnly: break
        default: values[field.id] = field.value
        }
    }

    // 붙여넣은 글은 읽지 못할 수 있다. 버릴 엔진에 먼저 넣어 봐야 실패했을 때 이 항목은 바뀐 것 없이 남는다.
    private func checkPasted(_ draft: ItemDraft, type: String) throws {
        let pasted = draft.fields.filter { $0.editor == .paste && $0.value != $0.original && (!$0.isNew || $0.isTemplate) }
        guard !pasted.isEmpty else { return }
        let scratch = VaultEngine(device: "check")
        let created = try scratch.run("item.create", input: CreateInput(type: type, title: ""))
        let id = try JSONDecoder().decode(IdInput.self, from: created.output).id
        for field in pasted { _ = try paste(field, into: id, of: scratch) }
    }

    private func paste(_ field: FieldDraft, into id: String, of engine: VaultEngine) throws -> [Data] {
        let op = field.kind == "recovery-codes" ? "item.recovery-codes-set" : "item.env-paste"
        do {
            return try engine.run(op, input: Paste(id: id, text: field.value)).effects
        } catch {
            throw SaveProblem(message: "\(field.label) 읽지 못함")
        }
    }

    private func saveSettings(_ field: FieldDraft, label: String) throws {
        let changedSettings =
            field.urlMatch != field.originalURLMatch || field.reauth != field.originalReauth
            || field.autosubmit != field.originalAutosubmit
        if field.label != label || field.kind != field.originalKind || changedSettings {
            var edit = EditField(item: item, field: field.id, label: field.label, kind: nil, urlMatch: nil)
            edit.kind = field.kind == field.originalKind ? nil : field.kind
            edit.urlMatch = field.urlMatch == field.originalURLMatch ? nil : field.urlMatch.rawValue
            edit.reauth = field.reauth == field.originalReauth ? nil : field.reauth
            edit.autosubmit = field.autosubmit == field.originalAutosubmit ? nil : field.autosubmit.rawValue
            _ = try run("item.edit-field", edit)
        }
    }

    // 고른 순서대로 하나씩 맨 뒤로 보내면 그 순서가 된다.
    private func arrange(_ draft: ItemDraft, sections: [String: String], placed: [String: String]) throws {
        for section in draft.sections where draft.keeps(section) {
            _ = try run("item.move-section", MoveSection(item: item, section: sections[section.id] ?? section.id))
        }
        for field in draft.fields {
            guard let id = field.isNew ? placed[field.id] : field.id else { continue }
            let section = field.section.map { sections[$0] ?? $0 }
            _ = try run("item.move-field", MoveField(item: item, field: id, section: section))
        }
    }

    private struct RemoveField: Encodable {
        let item: String
        let field: String
    }

    private struct RemoveSection: Encodable {
        let item: String
        let section: String
    }

    private struct AddField: Encodable {
        let item: String
        let kind: String
        let label: String
        let value: String
        let concealed: Bool
        let reauth: Bool
        let section: String?
    }

    private struct AddedField: Decodable {
        let field: String
    }

    private struct AddSection: Encodable {
        let item: String
        let label: String
    }

    private struct AddedSection: Decodable {
        let section: String
    }

    private struct EditSection: Encodable {
        let item: String
        let section: String
        let label: String
    }

    private struct MoveSection: Encodable {
        let item: String
        let section: String
    }

    private struct MoveField: Encodable {
        let item: String
        let field: String
        let section: String?
    }

    private struct Paste: Encodable {
        let id: String
        let text: String
    }

    private struct Edit: Encodable {
        let id: String
        let title: String?
        let tags: [String]?
        let fields: [String: String]
    }
}

private struct EditField: Encodable {
    let item: String
    let field: String
    let label: String?
    var kind: String?
    var urlMatch: String?
    var reauth: Bool?
    var autosubmit: String?

    enum CodingKeys: String, CodingKey {
        case item, field, label, kind, reauth, autosubmit
        case urlMatch = "url_match"
    }
}
