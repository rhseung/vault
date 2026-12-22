#if !os(watchOS)
import CloudKit
import Foundation

extension VaultSync {
    typealias FailedSave = CKSyncEngine.Event.SentRecordZoneChanges.FailedRecordSave

    func failed(_ failure: FailedSave, syncEngine: CKSyncEngine) {
        let id = failure.record.recordID
        switch failure.error.code {
        case .serverRecordChanged:
            // 파일은 내 쪽 암호문이 항상 최신 항목 키로 봉인한 것이다. 서버 판의 태그만 받아 덮어쓴다.
            if let server = failure.error.serverRecord, server.recordType == CloudKitSchema.RecordType.attachment.rawValue {
                storeAttachmentSystemFields(of: server)
            } else if let server = failure.error.serverRecord {
                receive(server)
            }
            syncEngine.state.add(pendingRecordZoneChanges: [.saveRecord(id)])
        case .zoneNotFound:
            guard scope.ownsZone else { break }
            syncEngine.state.add(pendingDatabaseChanges: [.saveZone(CKRecordZone(zoneID: zoneID))])
            syncEngine.state.add(pendingRecordZoneChanges: [.saveRecord(id)])
        case .unknownItem:
            if var entry = cache.entry(id.recordName) {
                entry.systemFields = nil
                try? cache.store(entry, for: id.recordName)
            }
            syncEngine.state.add(pendingRecordZoneChanges: [.saveRecord(id)])
        default:
            break
        }
    }
}
#endif
