#if os(macOS)
import Foundation

extension VaultSync {
    public func daemonRevision() -> Int { cache.revision }

    // 데몬은 CloudKit에 올린 것과 같은 암호문을 받아 자기 키로 연다. 앱의 로컬 사본을 그대로 넘긴다.
    public func daemonRecords() -> [JSONValue] {
        cache.ids().compactMap { id in
            guard let entry = cache.entry(id) else { return nil }
            return .object([
                "id": .string(id),
                "schema": .number(Double(entry.schema)),
                "key": .string(entry.key.base64EncodedString()),
                "content": .string(entry.content.base64EncodedString()),
            ])
        }
    }

    // `daemon.changes`의 결과. 데몬에서 바꾼 항목을 코어와 로컬 사본에 넣고 CloudKit으로 보낼 목록에 올린다.
    public func receiveFromDaemon(_ changes: JSONValue) {
        for put in changes["put"]?.array ?? [] {
            guard let id = put["id"]?.string,
                let key = put["key"]?.string.flatMap({ Data(base64Encoded: $0) }),
                let content = put["content"]?.string.flatMap({ Data(base64Encoded: $0) })
            else { continue }
            let schema = UInt32(clamping: Int(put["schema"]?.number ?? 1))
            let sealed = SealedItem(id: id, schema: schema, key: key, content: content)
            guard (try? handle.core.receiveItem(record: sealed)) != nil else { continue }
            let entry = RecordCache.Entry(systemFields: cache.entry(id)?.systemFields, schema: schema, key: key, content: content)
            try? cache.store(entry, for: id)
            engine?.state.add(pendingRecordZoneChanges: [.saveRecord(recordID(id))])
        }
        let deleted = (changes["deleted"]?.array ?? []).compactMap(\.string)
        let now = UInt64(Date().timeIntervalSince1970 * 1000)
        for id in deleted {
            try? handle.core.receiveTombstone(id: id, deletedMs: now)
        }
        let removed = (changes["removed_devices"]?.array ?? []).compactMap(\.string)
        let effects =
            deleted.map { ["effect": "delete-item", "id": $0] } + removed.map { ["effect": "remove-device", "id": $0] }
        record(effects: effects.compactMap { try? JSONSerialization.data(withJSONObject: $0) })
    }
}
#endif
