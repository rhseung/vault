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
    public var sort = ItemSort(rawValue: UserDefaults.standard.string(forKey: "itemSort") ?? "") ?? .title {
        didSet {
            UserDefaults.standard.set(sort.rawValue, forKey: "itemSort")
            reload()
        }
    }
    public var selection: String? {
        didSet {
            guard selection != oldValue else { return }
            picked = []
            revealed = [:]
            draft = nil
            loadDetail()
        }
    }
    public private(set) var items: [ItemSummary] = []
    // ⌘·⇧ 클릭으로 함께 고른 항목. 비어 있으면 selection 하나만 고른 것이다.
    public internal(set) var picked: Set<String> = []
    public private(set) var detail: ItemDetail?
    public private(set) var tags: [String] = []
    public private(set) var allCount = 0
    public private(set) var favoriteCount = 0
    public private(set) var twoFactorCount = 0
    public private(set) var atRiskCount = 0
    public private(set) var trashCount = 0
    public private(set) var archiveCount = 0
    public private(set) var categoryCounts: [ItemCategory: Int] = [:]
    public internal(set) var failure: String?
    public internal(set) var health = HealthReport.empty
    public internal(set) var checkingBreaches = false
    var revealed: [String: String] = [:]
    var draft: ItemDraft?
    #if os(macOS)
    var importReview: ImportReview?
    #endif
    var breachRanges: [String: String] = [:]
    var siteBreaches: [SiteBreach] = []
    var summaries: [String: ItemSummary] = [:]
    // 항목 창 모델. 그 창은 고른 항목 하나에 묶이고(pinned), 메인이 다시 읽거나 잠기면 따라간다.
    var pinned: String?
    let windows = NSHashTable<ItemsModel>.weakObjects()
    // 잠긴 항목 창은 메인이 다시 읽어도 따라 읽지 않는다. 공유 금고 엔진은 잠가도 상태가 남아 있다.
    var suspended = false

    var engine: VaultEngine
    var record: @MainActor ([Data]) -> Void
    // 고른 금고의 첨부파일을 봉인하고 받는 곳. 잠금을 풀고 동기화가 시작되면 앱이 넣는다.
    public var files: (any VaultFiles)? {
        didSet { for window in windows.allObjects where window.engine === engine { window.files = files } }
    }
    public var personalFiles: (any VaultFiles)? {
        didSet { if vault == nil { files = personalFiles } }
    }
    // 개인 금고 말고 공유 금고도 고를 수 있다. 고른 금고의 엔진과 동기화로 목록과 편집이 바뀐다.
    public internal(set) var vaults: [VaultChoice] = []
    public internal(set) var vault: String?
    let personal: (engine: VaultEngine, record: @MainActor ([Data]) -> Void)
    var resolve: @MainActor (String) -> VaultBinding? = { _ in nil }
    // 앱이 넣는다. 목록을 새로 읽을 때마다 만료일과 알림 날짜를 넘긴다.
    public var remind: (@MainActor ([ItemReminder]) async -> Void)?
    let copier: @MainActor (String, Bool) -> Void
    var confirm: @MainActor (String) async -> Bool = Authenticator.confirm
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

    public var isEditing: Bool { draft != nil }

    public func reload() {
        if suspended { return }
        scheduleReminders()
        do {
            let active = try list(trashed: false)
            let trashed = try list(trashed: true)
            let archived = try list(trashed: false, archived: true)
            health = try checkHealth()
            summaries = Dictionary(active.map { ($0.id, $0) }) { first, _ in first }
            allCount = active.count
            favoriteCount = active.count(where: \.favorite)
            twoFactorCount = active.count(where: \.twoFactor)
            atRiskCount = health.findings.count
            trashCount = trashed.count
            archiveCount = archived.count
            tags = Set(active.flatMap(\.tags)).sorted { $0.localizedStandardCompare($1) == .orderedAscending }
            categoryCounts = Dictionary(grouping: active) { ItemCategory.of($0.type) }.mapValues(\.count)
            if let pinned {
                items = (active + trashed + archived).filter { $0.id == pinned }
            } else {
                // 검색어는 목록에만 건다. 위에서 걸면 찾는 동안 사이드바의 개수와 태그까지 사라진다.
                let text = query.trimmingCharacters(in: .whitespaces)
                var shown = filter == .trash ? trashed : filter == .archive ? archived : active
                if !text.isEmpty {
                    shown = try list(query: text, trashed: filter == .trash, archived: filter == .archive)
                }
                items = favoritesFirst(sorted(filtered(shown)))
            }
            failure = nil
        } catch {
            failure = "\(error)"
        }
        picked.formIntersection(items.map(\.id))
        defer { for window in windows.allObjects { window.reload() } }
        if let pinned {
            if selection != pinned { selection = pinned } else { loadDetail() }
        } else if let selection, !items.contains(where: { $0.id == selection }) {
            self.selection = items.first?.id
        } else if selection == nil {
            selection = items.first?.id
        } else {
            loadDetail()
        }
    }

    public func lockDown() {
        GeneratedHistory.clear()
        Self.removeOpenedFiles()
        revealed = [:]
        breachRanges = [:]
        health = .empty
        draft = nil
        detail = nil
        items = []
        if pinned != nil { suspended = true }
        for window in windows.allObjects { window.lockDown() }
    }

    func toggleReveal(_ field: ItemDetail.Field) {
        if revealed[field.id] != nil {
            revealed[field.id] = nil
            return
        }
        reauthenticated(field, "\(field.label) 보기") { [weak self] approved in
            if let value = try? self?.concealedValue(field.id, approved: approved) { self?.revealed[field.id] = value }
        }
    }

    // 다시 확인할 칸은 Touch ID 뒤에 복사하므로, 실제로 복사했을 때만 done을 부른다.
    func copy(_ field: ItemDetail.Field, then done: @escaping @MainActor () -> Void = {}) {
        guard field.concealed else {
            copier(field.text, false)
            done()
            return
        }
        reauthenticated(field, "\(field.label) 복사") { [weak self] approved in
            guard let value = try? self?.concealedValue(field.id, approved: approved) else { return }
            self?.copier(value, true)
            done()
        }
    }

    // "볼 때 다시 확인"을 켠 칸은 잠금이 풀려 있어도 매번 Touch ID나 기기 암호를 묻는다.
    func reauthenticated(_ field: ItemDetail.Field, _ reason: String, then action: @escaping @MainActor (Bool) -> Void) {
        guard field.reauth == true else {
            action(false)
            return
        }
        let item = selection
        Task { @MainActor [weak self] in
            guard let self, await confirm(reason), selection == item else { return }
            action(true)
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
            draft?.isNew = true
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

    private func list(query: String? = nil, trashed: Bool, archived: Bool = false) throws -> [ItemSummary] {
        let result = try engine.run("item.list", input: ListInput(query: query, trashed: trashed, archived: archived))
        return try decoder.decode(ListOutput.self, from: result.output).items
    }

    private func filtered(_ items: [ItemSummary]) -> [ItemSummary] {
        switch filter {
        case .all, .trash, .archive: items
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

    private func concealedValue(_ field: String, approved: Bool = false) throws -> String? {
        try reveal(field: field, approved: approved)[field]
    }

    func allConcealedValues(approved: Bool = false) throws -> [String: String] {
        try reveal(field: nil, approved: approved)
    }

    private func reveal(field: String?, approved: Bool) throws -> [String: String] {
        guard let selection else { return [:] }
        let result = try engine.run("item.reveal", input: RevealInput(id: selection, field: field), approved: approved)
        return try decoder.decode(RevealOutput.self, from: result.output).values
    }
}

// 일회용 코드와 복구 코드. 클래스 본문 길이 제한 때문에 나눈다.
extension ItemsModel {
    func oneTimeCode() -> OneTimeCode? {
        guard let selection else { return nil }
        return oneTimeCode(for: selection)
    }

    func copyOneTimeCode(then done: @escaping @MainActor () -> Void = {}) {
        guard let id = selection else { return }
        let field = detail?.fields.first { $0.id == "otp" }
        guard let field else {
            if let code = oneTimeCode(for: id) {
                copier(code.code, true)
                done()
            }
            return
        }
        reauthenticated(field, "\(field.label) 복사") { [weak self] approved in
            guard let code = self?.oneTimeCode(for: id, approved: approved) else { return }
            self?.copier(code.code, true)
            done()
        }
    }

    func recoveryCodes(_ field: ItemDetail.Field) -> [RecoveryCode] {
        guard let raw = revealed[field.id], let data = raw.data(using: .utf8) else { return [] }
        return (try? JSONDecoder().decode([RecoveryCode].self, from: data)) ?? []
    }

    func copyRaw(_ value: String) {
        copier(value, true)
    }
}

struct IdInput: Codable {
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
    let archived: Bool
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
