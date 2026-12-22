#if os(macOS)
import Foundation
import Testing
import VaultKit

@MainActor
@Test func backupScheduleIsDueOnlyWithAFolderAndAfterTheInterval() throws {
    let suite = "backup-schedule-\(UUID().uuidString)"
    let defaults = try #require(UserDefaults(suiteName: suite))
    defer { defaults.removePersistentDomain(forName: suite) }
    let folder = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString, isDirectory: true)
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    defer { try? FileManager.default.removeItem(at: folder) }

    let schedule = BackupSchedule(defaults: defaults)
    #expect(!schedule.isDue())
    try schedule.choose(folder: folder)
    #expect(schedule.isDue())

    schedule.interval = .weekly
    let reopened = BackupSchedule(defaults: defaults)
    #expect(reopened.interval == .weekly)
    #expect(reopened.folder?.standardizedFileURL.path == folder.standardizedFileURL.path)
    reopened.interval = .off
    #expect(!reopened.isDue())
}
#endif
