#if !os(watchOS)
import CloudKit
import Foundation

// 복구 키로 봉인한 루트 키. 새 키트를 만들 때마다 덮어써서 이전 키트는 못 쓰게 된다.
public struct RecoverySlotFile: Sendable {
    private let url: URL

    public init(directory: URL) {
        url = directory.appendingPathComponent("RecoverySlot.sealed")
    }

    public func load() throws -> Data? {
        guard FileManager.default.fileExists(atPath: url.path) else { return nil }
        return try Data(contentsOf: url)
    }

    public func save(_ sealed: Data) throws {
        try FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
        try sealed.write(to: url, options: [.atomic, .completeFileProtectionUntilFirstUserAuthentication])
    }
}

public actor RecoverySlotCloud {
    private static var recordID: CKRecord.ID { CKRecord.ID(recordName: "recoveryslot") }
    private let database: CKDatabase

    public init(container: CKContainer) {
        database = container.privateCloudDatabase
    }

    public func fetch() async throws -> Data? {
        do {
            let record = try await database.record(for: Self.recordID)
            return record["sealed"] as? Data
        } catch let error as CKError where error.code == .unknownItem {
            return nil
        }
    }

    public func save(_ sealed: Data) async throws {
        let existing = try? await database.record(for: Self.recordID)
        let record = existing ?? CKRecord(recordType: CloudKitSchema.RecordType.recoverySlot.rawValue, recordID: Self.recordID)
        record["layout"] = 1 as NSNumber
        record["sealed"] = sealed as NSData
        _ = try await database.modifyRecords(saving: [record], deleting: [], savePolicy: .allKeys)
    }
}
#endif
