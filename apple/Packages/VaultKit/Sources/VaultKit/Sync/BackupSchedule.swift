#if os(macOS)
import Foundation
import Observation

// 외장 디스크는 이름이 바뀌거나 빠졌다 꽂히므로 경로 대신 북마크로 기억한다.
@MainActor
@Observable
public final class BackupSchedule {
    public enum Interval: Int, CaseIterable, Sendable {
        case daily = 1
        case weekly = 7
        case monthly = 30
        case off = 0
    }

    private enum Keys {
        static let bookmark = "backupFolderBookmark"
        static let interval = "backupInterval"
        static let last = "backupLast"
    }

    public private(set) var folder: URL?
    public private(set) var lastBackup: Date?
    public private(set) var failed = false
    public var interval: Interval {
        didSet { defaults.set(interval.rawValue, forKey: Keys.interval) }
    }

    private let defaults: UserDefaults

    public init(defaults: UserDefaults = .standard) {
        self.defaults = defaults
        interval = defaults.object(forKey: Keys.interval).flatMap { ($0 as? Int).flatMap(Interval.init(rawValue:)) } ?? .daily
        lastBackup = defaults.object(forKey: Keys.last) as? Date
        folder = resolveFolder()
    }

    public func choose(folder url: URL) throws {
        defaults.set(try url.bookmarkData(), forKey: Keys.bookmark)
        folder = url
    }

    public func isDue(now: Date = .now) -> Bool {
        guard folder != nil, interval != .off else { return false }
        guard let lastBackup else { return true }
        return now.timeIntervalSince(lastBackup) >= Double(interval.rawValue) * 86_400
    }

    public func runIfDue(session: VaultSession, now: Date = .now) async {
        guard isDue(now: now), session.engine.isUnlocked else { return }
        _ = try? await backUp(session: session, now: now)
    }

    @discardableResult
    public func backUp(session: VaultSession, now: Date = .now) async throws -> URL {
        guard let folder = folder ?? resolveFolder() else { throw CocoaError(.fileNoSuchFile) }
        do {
            let url = try await session.writeBackup(with: BackupWriter(folder: folder), now: now)
            lastBackup = now
            failed = false
            defaults.set(now, forKey: Keys.last)
            return url
        } catch {
            failed = true
            throw error
        }
    }

    private func resolveFolder() -> URL? {
        guard let bookmark = defaults.data(forKey: Keys.bookmark) else { return nil }
        var stale = false
        guard let url = try? URL(resolvingBookmarkData: bookmark, bookmarkDataIsStale: &stale) else { return nil }
        if stale, let fresh = try? url.bookmarkData() {
            defaults.set(fresh, forKey: Keys.bookmark)
        }
        return url
    }
}
#endif
