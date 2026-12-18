#if os(macOS)
import Foundation
import Testing
import VaultCore
import VaultKit

@Test func backupWriterKeepsTheNewestFilesAndTheyOpenWithTheRecoveryKey() throws {
    let folder = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString, isDirectory: true)
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    defer { try? FileManager.default.removeItem(at: folder) }

    let root = Data(repeating: 4, count: 32)
    let engine = VaultEngine(device: "mac")
    _ = try engine.createAccount(rootKey: root, account: "acct")
    let kit = try Recovery.makeKit(rootKey: root, account: "acct")
    let writer = BackupWriter(folder: folder, keep: 2)
    for second in 0..<3 {
        try writer.write(
            engine: engine,
            rootKey: root,
            account: "acct",
            recoverySlot: kit.slot,
            now: Date(timeIntervalSince1970: 1_797_552_000 + Double(second))
        )
    }
    let files = try writer.backups()
    #expect(files.count == 2)
    let bytes = try Data(contentsOf: try #require(files.first))
    #expect(try inspectBackup(bytes: bytes).account == "acct")
    #expect(try backupRootFromRecovery(bytes: bytes, recoveryKey: kit.text) == root)
}
#endif
