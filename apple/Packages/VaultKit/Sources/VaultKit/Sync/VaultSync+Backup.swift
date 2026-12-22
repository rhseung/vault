#if !os(watchOS)
import CloudKit

extension VaultSync {
    // 백업에서 되살린 항목은 서버에 없을 수 있어 전부 다시 올린다.
    public func upload(ids: [String]) {
        engine?.state.add(pendingRecordZoneChanges: ids.map { .saveRecord(recordID($0)) })
    }
}
#endif
