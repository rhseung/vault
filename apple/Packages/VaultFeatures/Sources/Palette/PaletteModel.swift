#if os(macOS)
import Foundation
import Observation
import VaultKit

public struct PaletteRow: Identifiable, Equatable, Sendable {
    public enum Kind: Equatable, Sendable {
        case item
        case code
        case field(id: String, concealed: Bool)
    }

    public let id: String
    public let item: String
    public let type: String
    public let title: String
    public let subtitle: String
    public let kind: Kind
    public let color: String?

    public init(item: String, type: String, title: String, subtitle: String, kind: Kind, color: String? = nil) {
        switch kind {
        case .item: id = item
        case .code: id = "\(item)#otp"
        case .field(let field, _): id = "\(item)/\(field)"
        }
        self.item = item
        self.type = type
        self.title = title
        self.subtitle = subtitle
        self.kind = kind
        self.color = color
    }
}

public enum PaletteChoice: Equatable, Sendable {
    // 받은 fill을 universal-values에 그대로 넘긴다.
    // remember면 이 앱에 이 항목을 기억해 다음부터 바로 채운다.
    case fill(item: String, fill: [String: JSONValue], remember: Bool = false)
    case copy(item: String, fill: [String: JSONValue])
    case show(item: String, fill: [String: JSONValue], label: String)
}

public enum PaletteKey: Equatable, Sendable {
    case up, down, enter, optionEnter, commandEnter, copy, right, left, large
}

public enum PaletteGate: Equatable, Sendable {
    case open, locked, unlocking
}

@MainActor
@Observable
public final class PaletteModel {
    public private(set) var gate = PaletteGate.open
    public var query = "" {
        didSet { if query != oldValue { refresh() } }
    }
    public private(set) var rows: [PaletteRow] = []
    public var selected = 0
    public private(set) var opened: (item: String, title: String)?

    private let daemon: DaemonCalling
    private let choose: @MainActor (PaletteChoice) -> Void
    private var task: Task<Void, Never>?
    private var preset: [PaletteRow]?
    @ObservationIgnored private var unlocking: Task<Void, Never>?
    private let openApp: @MainActor () -> Void
    private let settled: @MainActor (Bool) -> Void
    private let unlockSteps: Int
    private let unlockStep: Duration

    // openApp은 Touch ID를 띄울 맥 앱을 켜고, settled는 풀렸는지를 받아 팔레트로 키 입력을 되돌리거나 닫는다.
    public init(
        daemon: DaemonCalling,
        unlockSteps: Int = 120,
        unlockStep: Duration = .milliseconds(500),
        openApp: @escaping @MainActor () -> Void = {},
        settled: @escaping @MainActor (Bool) -> Void = { _ in },
        choose: @escaping @MainActor (PaletteChoice) -> Void
    ) {
        self.daemon = daemon
        self.unlockSteps = unlockSteps
        self.unlockStep = unlockStep
        self.openApp = openApp
        self.settled = settled
        self.choose = choose
    }

    public func unlock() {
        guard gate == .locked else { return }
        gate = .unlocking
        openApp()
        unlocking = Task {
            let opened = await waitForUnlock()
            guard !Task.isCancelled else { return }
            gate = opened ? .open : .locked
            if opened { refresh() }
            settled(opened)
        }
    }

    public func cancelUnlock() {
        unlocking?.cancel()
        unlocking = nil
        if gate == .unlocking { gate = .locked }
    }

    // 앱을 새로 켠 참이면 데몬이 아직 답하지 않을 수 있어, 답할 때 부탁한다.
    private func waitForUnlock() async -> Bool {
        var asked = false
        for _ in 0..<unlockSteps {
            if Task.isCancelled { return false }
            if !asked { asked = await requestUnlock() }
            if asked, let status = try? await daemon.call("daemon.status", input: .object([:])) {
                if status["locked"]?.bool == false { return true }
                if status["unlock_declined"]?.bool == true { return false }
            }
            try? await Task.sleep(for: unlockStep)
        }
        return false
    }

    // 데몬은 부탁을 받아 두고도 아직 잠겨 있다는 오류로 답한다.
    private func requestUnlock() async -> Bool {
        do {
            _ = try await daemon.call("daemon.unlock", input: .object([:]))
            return true
        } catch DaemonError.failed {
            return true
        } catch {
            return false
        }
    }

    private func failed(_ error: any Error) {
        guard !Task.isCancelled, DaemonError.needsUnlock(error) else { return }
        rows = []
        selected = 0
        if gate == .open { gate = .locked }
    }

    // 유니버설 자동완성이 후보를 여럿 찾으면 그 후보로 팔레트를 연다.
    public func present(candidates: [FillCandidate]) {
        cancelUnlock()
        gate = .open
        preset = candidates.map { PaletteRow(item: $0.id, type: "login", title: $0.title, subtitle: $0.subtitle, kind: .item) }
        opened = nil
        query = ""
        rows = preset ?? []
        selected = 0
    }

    public func reset() {
        cancelUnlock()
        preset = nil
        opened = nil
        query = ""
        refresh()
    }

    // 유니버설 자동완성 후보로 열렸을 때만 이 앱에 기억할 수 있다.
    public var linking: Bool { preset != nil && opened == nil }

    public var current: PaletteRow? {
        rows.indices.contains(selected) ? rows[selected] : nil
    }

    @discardableResult
    public func press(_ key: PaletteKey) -> Bool {
        guard gate == .open else {
            if key == .enter { unlock() }
            return key == .enter
        }
        switch key {
        case .up, .down, .left, .right: return move(key)
        case .enter: return act(on: current)
        case .commandEnter, .optionEnter, .copy, .large: return shortcut(key)
        }
    }

    private func move(_ key: PaletteKey) -> Bool {
        switch key {
        case .up: selected = max(0, selected - 1)
        case .down: selected = min(max(rows.count - 1, 0), selected + 1)
        case .left:
            guard opened != nil else { return false }
            opened = nil
            query = ""
            refresh()
        default:
            guard let row = current, row.kind == .item else { return false }
            open(row)
        }
        return true
    }

    private func shortcut(_ key: PaletteKey) -> Bool {
        guard let row = current else { return false }
        switch key {
        case .commandEnter:
            guard linking, let fill = Self.fill(for: row, copying: false) else { return false }
            choose(.fill(item: row.item, fill: fill, remember: true))
        case .optionEnter:
            choose(.fill(item: row.item, fill: ["fill": .string("one-time-code")]))
        case .copy:
            guard let fill = Self.fill(for: row, copying: true) else { return false }
            choose(.copy(item: row.item, fill: fill))
        default:
            guard let fill = Self.fill(for: row, copying: true) else { return false }
            choose(.show(item: row.item, fill: fill, label: Self.label(row)))
        }
        return true
    }

    public func pick(_ row: PaletteRow) {
        selected = rows.firstIndex(of: row) ?? selected
        act(on: row)
    }

    @discardableResult
    private func act(on row: PaletteRow?) -> Bool {
        guard let row else { return false }
        if row.kind == .item, row.type != "login" {
            open(row)
            return true
        }
        guard let fill = Self.fill(for: row, copying: false) else { return false }
        choose(.fill(item: row.item, fill: fill))
        return true
    }

    static func fill(for row: PaletteRow, copying: Bool) -> [String: JSONValue]? {
        switch row.kind {
        case .item:
            guard row.type == "login" else { return nil }
            return ["fill": .string(copying ? "password" : "login")]
        case .code:
            return ["fill": .string("one-time-code")]
        case .field(let id, _):
            return ["fill": .string("field"), "field": .string(id)]
        }
    }

    static func label(_ row: PaletteRow) -> String {
        switch row.kind {
        case .item: row.title
        case .code: "\(row.title) 인증 코드"
        case .field: row.subtitle.isEmpty ? row.title : row.subtitle
        }
    }

    private func open(_ row: PaletteRow) {
        opened = (row.item, row.title)
        query = ""
        refresh()
    }

    private func refresh() {
        task?.cancel()
        let query = query.trimmingCharacters(in: .whitespaces)
        if let opened {
            task = Task { await loadFields(of: opened.item, title: opened.title, matching: query) }
        } else if let preset, query.isEmpty {
            rows = preset
            selected = 0
        } else {
            task = Task { await search(query) }
        }
    }

    private func search(_ query: String) async {
        var input: [String: JSONValue] = [:]
        if !query.isEmpty { input["query"] = .string(query) }
        let listed: JSONValue
        do {
            listed = try await daemon.call("item.list", input: .object(input))
        } catch {
            failed(error)
            return
        }
        guard !Task.isCancelled else { return }
        gate = .open
        var found: [PaletteRow] = []
        for item in listed["items"]?.array ?? [] {
            let id = item["id"]?.string ?? ""
            let type = item["type"]?.string ?? ""
            let title = item["title"]?.string ?? ""
            let color = item["color"]?.string
            let subtitle = item["subtitle"]?.string ?? ""
            found.append(PaletteRow(item: id, type: type, title: title, subtitle: subtitle, kind: .item, color: color))
            if item["two_factor"] == .bool(true) {
                found.append(PaletteRow(item: id, type: type, title: "\(title) 인증 코드", subtitle: "", kind: .code, color: color))
            }
        }
        rows = found
        selected = 0
    }

    private func loadFields(of item: String, title: String, matching query: String) async {
        let detail: JSONValue
        do {
            detail = try await daemon.call("item.get", input: .object(["id": .string(item)]))
        } catch {
            failed(error)
            return
        }
        guard !Task.isCancelled else { return }
        gate = .open
        let type = detail["type"]?.string ?? ""
        let color = detail["color"]?.string
        rows = (detail["fields"]?.array ?? []).compactMap { field in
            let id = field["id"]?.string ?? ""
            let label = field["label"]?.string ?? id
            let concealed = field["concealed"] == .bool(true)
            let shown = field["display"]?.strings.first ?? field["value"]?.string ?? ""
            let kind = field["kind"]?.string ?? ""
            guard concealed || !shown.isEmpty, kind != "recovery-codes", kind != "passkey" else { return nil }
            guard query.isEmpty || label.localizedCaseInsensitiveContains(query) else { return nil }
            return PaletteRow(
                item: item,
                type: type,
                title: label,
                subtitle: concealed ? "" : shown,
                kind: .field(id: id, concealed: concealed),
                color: color
            )
        }
        selected = 0
    }
}
#endif
