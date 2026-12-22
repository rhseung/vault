import Foundation
import Observation
import VaultKit

@MainActor
@Observable
public final class ItemsModel {
    public var filter: ItemFilter = .all {
        didSet { reload() }
    }
    public var query = "" {
        didSet { reload() }
    }
    public var selection: String? {
        didSet {
            guard selection != oldValue else { return }
            revealed = [:]
            draft = nil
            loadDetail()
        }
    }
    public private(set) var items: [ItemSummary] = []
    public private(set) var detail: ItemDetail?
    public private(set) var tags: [String] = []
    public private(set) var allCount = 0
    public private(set) var favoriteCount = 0
    public private(set) var twoFactorCount = 0
    public private(set) var atRiskCount = 0
    public private(set) var trashCount = 0
    public private(set) var categoryCounts: [ItemCategory: Int] = [:]
    public private(set) var failure: String?
    public internal(set) var health = HealthReport.empty
    public internal(set) var checkingBreaches = false
    private(set) var revealed: [String: String] = [:]
    var draft: ItemDraft?
    var breachRanges: [String: String] = [:]
    var summaries: [String: ItemSummary] = [:]

    private(set) var engine: VaultEngine
    private(set) var record: @MainActor ([Data]) -> Void
    // 개인 금고 말고 공유 금고도 고를 수 있다. 고른 금고의 엔진과 동기화로 목록과 편집이 바뀐다.
    public private(set) var vaults: [VaultChoice] = []
    public private(set) var vault: String?
    private let personal: (engine: VaultEngine, record: @MainActor ([Data]) -> Void)
    private var resolve: @MainActor (String) -> VaultBinding? = { _ in nil }
    let copier: @MainActor (String, Bool) -> Void
    let breaches: BreachRanges?
    let decoder: JSONDecoder = {
        let decoder = JSONDecoder()
        decoder.keyDecodingStrategy = .convertFromSnakeCase
        return decoder
    }()

    public init(
        engine: VaultEngine,
        record: @escaping @MainActor ([Data]) -> Void = { _ in },
        copier: @escaping @MainActor (String, Bool) -> Void = { _, _ in },
        breaches: BreachRanges? = nil
    ) {
        self.engine = engine
        self.record = record
        personal = (engine, record)
        self.copier = copier
        self.breaches = breaches
    }

    public func setVaults(_ choices: [VaultChoice], resolve: @escaping @MainActor (String) -> VaultBinding?) {
        vaults = choices
        self.resolve = resolve
        if let vault, !choices.contains(where: { $0.id == vault }) {
            open(vault: nil)
        }
    }

    // nil은 개인 금고다.
    public func open(vault id: String?) {
        guard id != vault else { return }
        if let id, let binding = resolve(id) {
            engine = binding.engine
            record = binding.record
            vault = id
        } else {
            engine = personal.engine
            record = personal.record
            vault = nil
        }
        selection = nil
        filter = .all
        reload()
    }

    public var isEditing: Bool { draft != nil }

    public func reload() {
        do {
            let active = try list(trashed: false)
            let trashed = try list(trashed: true)
            health = try checkHealth()
            summaries = Dictionary(active.map { ($0.id, $0) }) { first, _ in first }
            allCount = active.count
            favoriteCount = active.count(where: \.favorite)
            twoFactorCount = active.count(where: \.twoFactor)
            atRiskCount = health.findings.count
            trashCount = trashed.count
            tags = Array(Set(active.flatMap(\.tags))).sorted()
            categoryCounts = Dictionary(grouping: active) { ItemCategory.of($0.type) }.mapValues(\.count)
            items = filtered(filter == .trash ? trashed : active)
            failure = nil
        } catch {
            failure = "\(error)"
        }
        if let selection, !items.contains(where: { $0.id == selection }) {
            self.selection = items.first?.id
        } else if selection == nil {
            selection = items.first?.id
        } else {
            loadDetail()
        }
    }

    public func lockDown() {
        revealed = [:]
        breachRanges = [:]
        health = .empty
        draft = nil
        detail = nil
        items = []
    }

    func toggleReveal(_ field: ItemDetail.Field) {
        if revealed[field.id] != nil {
            revealed[field.id] = nil
        } else if let value = try? concealedValue(field.id) {
            revealed[field.id] = value
        }
    }

    func copy(_ field: ItemDetail.Field) {
        guard field.concealed else {
            copier(field.text, false)
            return
        }
        if let value = try? concealedValue(field.id) {
            copier(value, true)
        }
    }

    public func create(type: String, title: String) {
        perform {
            let result = try engine.run("item.create", input: CreateInput(type: type, title: title))
            record(result.effects)
            let id = try decoder.decode(IdInput.self, from: result.output).id
            filter = .all
            selection = id
            beginEditing()
        }
    }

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
            self.draft = nil
            reload()
        }
    }

    func trash() {
        guard let id = selection else { return }
        perform { try run("item.trash", id: id) }
    }

    public var isFavorite: Bool {
        items.first { $0.id == selection }?.favorite ?? false
    }

    func toggleFavorite() {
        guard let id = selection else { return }
        let favorite = !isFavorite
        perform { record(try engine.run("item.edit", input: FavoriteInput(id: id, favorite: favorite)).effects) }
    }

    func paint(_ color: String?) {
        guard let id = selection else { return }
        perform { record(try engine.run("item.edit", input: ColorInput(id: id, color: color ?? "")).effects) }
    }

    func restore() {
        guard let id = selection else { return }
        perform { try run("item.restore", id: id) }
    }

    func purge() {
        guard let id = selection else { return }
        perform { try run("item.purge", id: id) }
    }

    func perform(_ body: () throws -> Void) {
        do {
            try body()
            failure = nil
        } catch {
            failure = "\(error)"
        }
        reload()
    }

    private func run(_ op: String, id: String) throws {
        record(try engine.run(op, input: IdInput(id: id)).effects)
    }

    private func list(trashed: Bool) throws -> [ItemSummary] {
        let text = query.trimmingCharacters(in: .whitespaces)
        let result = try engine.run("item.list", input: ListInput(query: text.isEmpty ? nil : text, trashed: trashed))
        return try decoder.decode(ListOutput.self, from: result.output).items
    }

    private func filtered(_ items: [ItemSummary]) -> [ItemSummary] {
        switch filter {
        case .all, .trash: items
        case .favorites: items.filter(\.favorite)
        case .twoFactor: items.filter(\.twoFactor)
        case .atRisk: items.filter { health.items.contains($0.id) }
        case .category(let category): items.filter { category.types.contains($0.type) }
        case .tag(let tag): items.filter { $0.tags.contains(tag) }
        }
    }

    private func loadDetail() {
        guard let selection else {
            detail = nil
            return
        }
        detail = try? decoder.decode(ItemDetail.self, from: engine.run("item.get", input: IdInput(id: selection)).output)
    }

    private func concealedValue(_ field: String) throws -> String? {
        try reveal(field: field)[field]
    }

    private func allConcealedValues() throws -> [String: String] {
        try reveal(field: nil)
    }

    private func reveal(field: String?) throws -> [String: String] {
        guard let selection else { return [:] }
        let result = try engine.run("item.reveal", input: RevealInput(id: selection, field: field))
        return try decoder.decode(RevealOutput.self, from: result.output).values
    }
}

// 일회용 코드와 복구 코드. 클래스 본문 길이 제한 때문에 나눈다.
extension ItemsModel {
    func oneTimeCode() -> OneTimeCode? {
        guard let selection else { return nil }
        return oneTimeCode(for: selection)
    }

    func copyOneTimeCode() {
        if let code = oneTimeCode() { copier(code.code, true) }
    }

    func recoveryCodes(_ field: ItemDetail.Field) -> [RecoveryCode] {
        guard let raw = revealed[field.id], let data = raw.data(using: .utf8) else { return [] }
        return (try? JSONDecoder().decode([RecoveryCode].self, from: data)) ?? []
    }

    func copyRaw(_ value: String) {
        copier(value, true)
    }
}

private struct IdInput: Codable {
    let id: String
}

private struct FavoriteInput: Encodable {
    let id: String
    let favorite: Bool
}

private struct ColorInput: Encodable {
    let id: String
    let color: String
}

private struct CreateInput: Encodable {
    let type: String
    let title: String
}

private struct ListInput: Encodable {
    let query: String?
    let trashed: Bool
}

private struct ListOutput: Decodable {
    let items: [ItemSummary]
}

private struct RevealInput: Encodable {
    let id: String
    let field: String?
}

private struct RevealOutput: Decodable {
    let values: [String: String]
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
