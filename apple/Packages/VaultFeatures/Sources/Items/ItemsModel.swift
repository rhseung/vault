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
    public private(set) var health = HealthReport.empty
    public private(set) var checkingBreaches = false
    private(set) var revealed: [String: String] = [:]
    var draft: ItemDraft?
    private var breachRanges: [String: String] = [:]
    private var summaries: [String: ItemSummary] = [:]

    private let engine: VaultEngine
    private let record: @MainActor ([Data]) -> Void
    private let copier: @MainActor (String, Bool) -> Void
    private let breaches: BreachRanges?
    private let decoder: JSONDecoder = {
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
        self.copier = copier
        self.breaches = breaches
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

    func addField() {
        let field = FieldDraft(id: UUID().uuidString, label: "", value: "", original: "", section: nil, concealed: false, isNew: true)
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

    func restore() {
        guard let id = selection else { return }
        perform { try run("item.restore", id: id) }
    }

    func purge() {
        guard let id = selection else { return }
        perform { try run("item.purge", id: id) }
    }

    private func perform(_ body: () throws -> Void) {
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

    func oneTimeCode() -> OneTimeCode? {
        guard let selection else { return nil }
        return try? decoder.decode(OneTimeCode.self, from: engine.run("item.otp-code", input: IdInput(id: selection)).output)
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

    func summary(_ id: String) -> ItemSummary? {
        summaries[id]
    }

    // 유출 여부는 비밀번호 해시 앞 다섯 글자만 밖에 묻는다. 결과는 잠글 때까지 들고 있다.
    public func checkBreaches() async {
        guard let breaches, !checkingBreaches else { return }
        checkingBreaches = true
        defer { checkingBreaches = false }
        breachRanges = await breaches.ranges(for: health.breachPrefixes)
        reload()
    }

    func open(_ id: String, editing: Bool) {
        filter = .all
        selection = id
        if editing { beginEditing() }
    }

    private func checkHealth() throws -> HealthReport {
        let result = try engine.run("item.health", input: HealthInput(ranges: breachRanges))
        return try decoder.decode(HealthReport.self, from: result.output)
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

private struct IdInput: Codable {
    let id: String
}

private struct FavoriteInput: Encodable {
    let id: String
    let favorite: Bool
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

struct OneTimeCode: Decodable, Equatable {
    let code: String
    let remainingSeconds: Double
    let period: Double
}

struct RecoveryCode: Decodable, Equatable {
    let code: String
    let used: Bool

    init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        code = try container.decode(String.self, forKey: .code)
        used = try container.decodeIfPresent(Bool.self, forKey: .used) ?? false
    }

    private enum CodingKeys: String, CodingKey { case code, used }
}

private struct HealthInput: Encodable {
    let ranges: [String: String]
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
                    kind: field.concealed ? "concealed" : "text",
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
