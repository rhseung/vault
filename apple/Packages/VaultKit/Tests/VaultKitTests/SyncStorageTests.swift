import CloudKit
import Foundation
import Testing
import VaultKit

private func temporary() -> URL {
    FileManager.default.temporaryDirectory.appending(path: UUID().uuidString, directoryHint: .isDirectory)
}

@Test func recordCacheKeepsSealedRecordsAndSystemFields() throws {
    let cache = RecordCache(directory: temporary())
    defer { cache.removeAll() }
    let id = CKRecord.ID(recordName: "item-1", zoneID: CKRecordZone.ID(zoneName: "vault-personal"))
    let record = CKRecord(recordType: "Item", recordID: id)
    let entry = RecordCache.Entry(
        systemFields: RecordCache.systemFields(of: record),
        schema: 1,
        key: Data([1, 2, 3]),
        content: Data([4, 5, 6])
    )
    try cache.store(entry, for: "item-1")
    #expect(cache.ids() == ["item-1"])
    #expect(cache.entry("item-1") == entry)
    #expect(cache.record(for: id)?.recordID == id)
    cache.remove("item-1")
    #expect(cache.ids().isEmpty)
}

@Test func changingTheCloudKitEnvironmentKeepsCiphertextAndDropsServerState() throws {
    let cache = RecordCache(directory: temporary())
    defer { cache.removeAll() }
    let record = CKRecord(recordType: "Item", recordID: CKRecord.ID(recordName: "item-1"))
    let entry = RecordCache.Entry(systemFields: RecordCache.systemFields(of: record), schema: 1, key: Data([1]), content: Data([2]))
    try cache.store(entry, for: "item-1")
    #expect(try !cache.adopt(environment: "Development"))
    #expect(cache.entry("item-1") == entry)
    #expect(try cache.adopt(environment: "Production"))
    #expect(cache.entry("item-1") == RecordCache.Entry(systemFields: nil, schema: 1, key: Data([1]), content: Data([2])))
    #expect(try !cache.adopt(environment: "Production"))
}

@Test func pendingQueueKeepsWhatFailedToApply() throws {
    let queue = PendingQueue(directory: temporary())
    defer { try? FileManager.default.removeItem(at: queue.directory) }
    try queue.enqueue(SealedItem(id: "a", schema: 1, key: Data([1]), content: Data([2])))
    struct Locked: Error {}
    var seen: [String] = []
    queue.drain { item in
        seen.append(item.id)
        throw Locked()
    }
    queue.drain { seen.append($0.id) }
    queue.drain { seen.append($0.id) }
    #expect(seen == ["a", "a"])
}

private struct CreateInput: Encodable {
    let type: String
    let title: String
}

@Test func anotherDeviceUnlocksWithTheSameRootKey() throws {
    let root = Data(repeating: 9, count: 32)
    let mac = VaultEngine(device: "mac")
    let bundle = try mac.createAccount(rootKey: root, account: "acct")
    #expect(mac.isUnlocked)
    _ = try mac.run("item.create", input: CreateInput(type: "login", title: "Example"))
    let phone = VaultEngine(device: "phone")
    #expect(!phone.isUnlocked)
    try phone.unlock(rootKey: root, account: "acct", bundle: bundle)
    #expect(phone.isUnlocked)
    try phone.lock()
    #expect(!phone.isUnlocked)
}
