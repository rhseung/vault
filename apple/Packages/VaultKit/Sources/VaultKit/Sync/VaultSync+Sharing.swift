#if !os(watchOS)
import CloudKit
import Foundation

extension VaultSync {
    public var zone: CKRecordZone.ID { zoneID }

    public func sharing() -> [CKRecord] {
        Array(sharingRecords.values)
    }

    // 구성원·봉투·이름 레코드는 항목과 달리 그 자리에서 바로 저장한다. 순서가 중요해서다(금고 키를 받은 뒤 항목을 연다).
    // 금고 키를 바꾼 뒤 봉투를 다시 쓸 때 변경 태그 없이 덮어써야 해서 allKeys로 저장한다.
    public func save(sharing records: [CKRecord], deleting names: [String] = []) async throws {
        let (saved, _) = try await database.modifyRecords(
            saving: records,
            deleting: names.map { CKRecord.ID(recordName: $0, zoneID: zoneID) },
            savePolicy: .allKeys
        )
        for case (_, .success(let record)) in saved {
            sharingRecords[record.recordID.recordName] = record
        }
        for name in names {
            sharingRecords[name] = nil
        }
    }

    // 금고 키를 막 받은 구성원처럼 캐시만 있고 코어에 아직 안 들어간 항목을 다시 넣는다.
    public func refetchAll() async throws {
        try await engine?.fetchChanges()
        loadCache()
    }
}
#endif
