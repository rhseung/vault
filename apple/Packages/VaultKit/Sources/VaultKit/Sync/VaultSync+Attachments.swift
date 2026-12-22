#if !os(watchOS)
import CloudKit
import Foundation
import VaultCore

public enum AttachmentError: Error, Equatable {
    case missing
    case tooLarge
}

// 항목에 붙인 파일을 봉인해 Attachment 레코드로 올리고 받는다. 파일 키는 항목 키에서 나오므로 항목 키가 바뀌면 다시 봉인한다.
public protocol VaultFiles: Sendable {
    func attach(_ data: Data, id: String, to item: String) async throws
    func open(_ id: String, of item: String) async throws -> Data
    func detach(_ id: String) async
}

extension VaultSync: VaultFiles {
    public static let maxAttachmentBytes = 100 * 1024 * 1024
    static let attachmentPrefix = "file-"

    var files: AttachmentStore {
        AttachmentStore(directory: cache.directory.appending(path: "files", directoryHint: .isDirectory))
    }

    public func attach(_ data: Data, id: String, to item: String) throws {
        guard data.count <= Self.maxAttachmentBytes else { throw AttachmentError.tooLarge }
        let key = try itemKey(item)
        let sealed = try handle.core.sealAttachment(item: item, itemKey: key, attachment: id, plaintext: data)
        try files.store(sealed, entry: .init(item: item), for: id)
        engine?.state.add(pendingRecordZoneChanges: [.saveRecord(recordID(Self.attachmentPrefix + id))])
    }

    public func open(_ id: String, of item: String) async throws -> Data {
        if files.sealed(id) == nil {
            try await download(id)
        }
        guard let sealed = files.sealed(id), let key = cache.entry(item)?.key else { throw AttachmentError.missing }
        return try handle.core.openAttachment(item: item, itemKey: key, attachment: id, sealed: sealed)
    }

    public func detach(_ id: String) {
        files.remove(id)
        engine?.state.add(pendingRecordZoneChanges: [.deleteRecord(recordID(Self.attachmentPrefix + id))])
    }

    // 아직 한 번도 봉인하지 않은 새 항목은 항목 키가 없다. 지금 봉인해 키를 정하고 그 레코드를 보낼 목록에 올린다.
    private func itemKey(_ item: String) throws -> Data {
        if let key = cache.entry(item)?.key { return key }
        let sealed = try handle.core.sealItem(id: item, previousKey: nil)
        try cache.store(.init(systemFields: nil, schema: sealed.schema, key: sealed.key, content: sealed.content), for: item)
        engine?.state.add(pendingRecordZoneChanges: [.saveRecord(recordID(item))])
        return sealed.key
    }

    private func download(_ id: String) async throws {
        let record = try await database.record(for: recordID(Self.attachmentPrefix + id))
        receiveAttachment(record)
    }

    func outgoingAttachment(_ id: CKRecord.ID) -> CKRecord? {
        let name = String(id.recordName.dropFirst(Self.attachmentPrefix.count))
        guard let entry = files.entry(name), files.sealed(name) != nil else {
            engine?.state.remove(pendingRecordZoneChanges: [.saveRecord(id)])
            return nil
        }
        let type = CloudKitSchema.RecordType.attachment.rawValue
        let record = entry.systemFields.flatMap(RecordCache.record(fromSystemFields:)) ?? CKRecord(recordType: type, recordID: id)
        record["item"] = CKRecord.Reference(recordID: recordID(entry.item), action: .deleteSelf)
        record["content"] = CKAsset(fileURL: files.url(name))
        return record
    }

    func receiveAttachment(_ record: CKRecord) {
        let name = String(record.recordID.recordName.dropFirst(Self.attachmentPrefix.count))
        guard let item = (record["item"] as? CKRecord.Reference)?.recordID.recordName,
            let url = (record["content"] as? CKAsset)?.fileURL,
            let sealed = try? Data(contentsOf: url)
        else { return }
        try? files.store(sealed, entry: .init(item: item, systemFields: RecordCache.systemFields(of: record)), for: name)
    }

    func storeAttachmentSystemFields(of record: CKRecord) {
        let name = String(record.recordID.recordName.dropFirst(Self.attachmentPrefix.count))
        guard var entry = files.entry(name) else { return }
        entry.systemFields = RecordCache.systemFields(of: record)
        try? files.store(entry, for: name)
    }

    // 금고 키를 바꾸면 항목 키도 새로 생긴다. 옛 키로 연 파일을 새 키로 다시 봉인해야 다른 기기가 열 수 있다.
    func rekeyAttachments(of item: String, from old: Data, to new: Data) {
        guard old != new else { return }
        for id in files.ids(of: item) {
            guard let entry = files.entry(id),
                let sealed = files.sealed(id),
                let plain = try? handle.core.openAttachment(item: item, itemKey: old, attachment: id, sealed: sealed),
                let resealed = try? handle.core.sealAttachment(item: item, itemKey: new, attachment: id, plaintext: plain)
            else { continue }
            try? files.store(resealed, entry: entry, for: id)
            engine?.state.add(pendingRecordZoneChanges: [.saveRecord(recordID(Self.attachmentPrefix + id))])
        }
    }
}
#endif
