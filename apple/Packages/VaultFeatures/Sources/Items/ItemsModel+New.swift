import Foundation
import VaultKit

extension ItemsModel {
    static let newItemTypes: [ItemTypeInfo] = {
        let order = ItemCategory.allCases.flatMap(\.types)
        let rank = Dictionary(uniqueKeysWithValues: order.enumerated().map { ($1, $0) })
        return VaultEngine.itemTypes.sorted { rank[$0.id, default: order.count] < rank[$1.id, default: order.count] }
    }()

    public func create(type: String, title: String) {
        // 편집 중에 만들면 쓰던 값이 사라진다.
        guard !isEditing else { return }
        // 검색어가 남아 있으면 새 항목이 목록에서 걸러져 고른 항목이 바뀌고 편집기가 닫힌다.
        query = ""
        perform {
            let result = try engine.run("item.create", input: CreateInput(type: type, title: title))
            record(result.effects)
            let id = try decoder.decode(IdInput.self, from: result.output).id
            filter = .all
            selection = id
            beginEditing()
            draft?.isNew = true
            for field in missingFields { draft?.add(field, of: type) }
            if let layout = draft?.layout { draft?.originalLayout = layout }
        }
    }

    // 타입에는 있는데 편집 중인 항목에는 없는 칸.
    var missingFields: [FieldInfo] {
        guard let draft, let type = Self.type(detail?.type) else { return [] }
        let present = Set(draft.fields.map(\.id))
        return type.fields.filter { !present.contains($0.id) && !Self.setElsewhere.contains($0.kind) }
    }

    func addField(_ field: FieldInfo) {
        guard let type = detail?.type else { return }
        draft?.add(field, of: type)
    }

    // 편집기에서 값을 적을 수 없는 종류. 파일은 끌어다 붙이고 패스키는 사이트에서 만든다.
    private static let setElsewhere: Set<String> = ["passkey", "file", "reference"]

    fileprivate static func type(_ id: String?) -> ItemTypeInfo? {
        VaultEngine.itemTypes.first { $0.id == id }
    }
}

extension ItemDraft {
    @MainActor
    mutating func add(_ field: FieldInfo, of type: String) {
        if let section = field.section, !sections.contains(where: { $0.id == section }) {
            let label = ItemsModel.type(type)?.sections.first { $0.id == section }?.label.ko ?? ""
            sections.append(SectionDraft(id: section, label: label, original: label, isNew: true, isTemplate: true))
        }
        fields.append(
            FieldDraft(
                id: field.id,
                label: field.label.ko,
                value: "",
                original: "",
                section: field.section,
                concealed: field.concealed,
                kind: field.kind,
                originalKind: field.kind,
                custom: false,
                isNew: true,
                templateLabel: field.label.ko
            )
        )
    }
}

private struct CreateInput: Encodable {
    let type: String
    let title: String
}
