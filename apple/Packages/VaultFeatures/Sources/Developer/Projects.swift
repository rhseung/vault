#if os(macOS)
import Foundation
import VaultKit

public struct ProjectSource: Equatable, Sendable {
    public enum Kind: String, Sendable {
        case ref, sealed, value, provider, lease, missing
    }

    public let kind: Kind
    public let reference: String?
    public let detail: String?
    public let itemTitle: String?
    public let itemType: String?
    public let itemColor: String?
    public let expiresInDays: Int?
    public let unresolved: Bool

    init(_ value: JSONValue) {
        kind = value["kind"]?.string.flatMap(Kind.init(rawValue:)) ?? .missing
        reference = value["ref"]?.string
        detail = value["provider"]?.string ?? value["lease"]?.string ?? value["from"]?.string
        itemTitle = value["item"]?["title"]?.string
        itemType = value["item"]?["type"]?.string
        itemColor = value["item"]?["color"]?.string
        expiresInDays = value["expires_in_days"]?.number.map { Int($0) }
        unresolved = value["unresolved"]?.bool ?? false
    }

    var label: String {
        switch kind {
        case .ref: itemTitle ?? reference ?? ""
        case .sealed: "봉인된 값"
        case .value: "vault.toml 값"
        case .provider: detail ?? "provider"
        case .lease: detail ?? "lease"
        case .missing: "없음"
        }
    }

    // 프로필끼리 비교할 때는 값이 아니라 어디서 오는지만 본다.
    func sameOrigin(as other: ProjectSource) -> Bool {
        kind == other.kind && reference == other.reference && detail == other.detail
    }

    static let soon = 30

    var expiry: String? {
        guard let days = expiresInDays, days <= Self.soon else { return nil }
        return days < 0 ? "만료됨" : days == 0 ? "오늘 만료" : "\(days)일 남음"
    }
}

public struct ProjectKey: Identifiable, Equatable, Sendable {
    public var id: String { name }
    public let name: String
    public let base: ProjectSource?
    public let overrides: [String: ProjectSource]

    init?(_ value: JSONValue) {
        guard let name = value["name"]?.string else { return nil }
        self.name = name
        base = value["base"].flatMap { $0 == .null ? nil : ProjectSource($0) }
        if case .object(let profiles) = value["profiles"] {
            overrides = profiles.mapValues(ProjectSource.init)
        } else {
            overrides = [:]
        }
    }

    public func source(in profile: String?) -> ProjectSource? {
        profile.flatMap { overrides[$0] } ?? base
    }

    public func differs(in profile: String?) -> Bool {
        guard let profile, let override = overrides[profile] else { return false }
        guard let base else { return true }
        return !override.sameOrigin(as: base)
    }
}

public struct Project: Identifiable, Equatable, Sendable {
    public var id: String { path }
    public let path: String
    public let name: String
    public let profiles: [String]
    public let keys: [ProjectKey]
    public let error: String?

    init?(_ value: JSONValue) {
        guard let path = value["path"]?.string else { return nil }
        self.path = path
        name = value["name"]?.string ?? URL(fileURLWithPath: path).lastPathComponent
        profiles = (value["profiles"]?.array ?? []).compactMap(\.string)
        keys = (value["keys"]?.array ?? []).compactMap(ProjectKey.init)
        error = value["error"]?.string
    }

    public var expiring: [ProjectKey] {
        keys.filter { key in
            ([key.base].compactMap { $0 } + key.overrides.values).contains { $0.expiry != nil }
        }
    }

    var displayPath: String {
        let home = FileManager.default.homeDirectoryForCurrentUser.path
        return path.hasPrefix(home) ? "~" + path.dropFirst(home.count) : path
    }
}

extension DeveloperModel {
    func loadProjects() {
        let response = try? call("daemon.projects", .object([:]))
        projects = (response?["projects"]?.array ?? []).compactMap(Project.init)
    }

    public func addProject(_ folder: URL) {
        do {
            _ = try call("daemon.project.add", .object(["path": .string(folder.path)]))
            projectProblem = nil
        } catch {
            projectProblem = "\(folder.lastPathComponent)에 vault.toml이 없음"
        }
        loadProjects()
    }

    public func forget(_ project: Project) {
        _ = try? call("daemon.project.forget", .object(["path": .string(project.path)]))
        if selectedProject == project.id {
            selectedProject = nil
        }
        loadProjects()
    }
}
#endif
