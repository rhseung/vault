#if !os(watchOS)
import CloudKit
import Foundation
import VaultCore

// UniFFI 객체는 안에서 Mutex로 지키므로 여러 스레드에서 불러도 된다.
struct CoreHandle: @unchecked Sendable {
    let core: Core
}

public enum VaultScope: Sendable, Equatable {
    case personal
    // 내가 만든 공유 금고는 내 개인 DB의 존이고, 남이 만든 것은 공유 DB에 그 사람 이름으로 보인다.
    case sharedByMe
    case sharedWithMe(owner: String)

    // 공유 DB에는 존을 만들 수 없다. 남의 존은 공유를 받을 때 이미 있다.
    var ownsZone: Bool {
        if case .sharedWithMe = self { false } else { true }
    }
}

public actor VaultSync: CKSyncEngineDelegate {
    let handle: CoreHandle
    let cache: RecordCache
    private let queue: PendingQueue?
    let database: CKDatabase
    let zoneID: CKRecordZone.ID
    private let scope: VaultScope
    var engine: CKSyncEngine?
    // 기기 레코드는 작아서 캐시에 두지 않는다. 덮어쓸 때 변경 태그가 맞도록 받은 레코드만 들고 있는다.
    private var deviceRecords: [String: CKRecord] = [:]
    private var resendsAll: Bool
    // 공유 금고의 구성원, 금고 키 봉투, 이름 레코드. 봉인과 확인은 SharedVaults가 한다.
    var sharingRecords: [String: CKRecord] = [:]
    static let sharingTypes: Set<String> = [
        CloudKitSchema.RecordType.member.rawValue,
        CloudKitSchema.RecordType.shareKey.rawValue,
        CloudKitSchema.RecordType.vaultInfo.rawValue,
    ]

    public init(
        engine: VaultEngine,
        cache: RecordCache,
        queue: PendingQueue?,
        container: CKContainer,
        scope: VaultScope = .personal,
        environment: String = CloudKitSchema.environment
    ) throws {
        resendsAll = try cache.adopt(environment: environment)
        handle = CoreHandle(core: engine.core)
        self.cache = cache
        self.queue = queue
        self.scope = scope
        let zoneName = CloudKitSchema.zoneName(vault: try engine.core.vaultName())
        switch scope {
        case .personal, .sharedByMe:
            database = container.privateCloudDatabase
            zoneID = CKRecordZone.ID(zoneName: zoneName)
        case .sharedWithMe(let owner):
            database = container.sharedCloudDatabase
            zoneID = CKRecordZone.ID(zoneName: zoneName, ownerName: owner)
        }
    }

    public func start() {
        guard engine == nil else { return }
        let configuration = CKSyncEngine.Configuration(
            database: database,
            stateSerialization: cache.loadState(),
            delegate: self
        )
        let engine = CKSyncEngine(configuration)
        if scope.ownsZone {
            engine.state.add(pendingDatabaseChanges: [.saveZone(CKRecordZone(zoneID: zoneID))])
        }
        self.engine = engine
    }

    // 잠금을 푼 직후에 부른다. 오프라인이어도 마지막 사본으로 쓸 수 있다.
    public func loadCache() {
        for id in cache.ids() {
            guard let entry = cache.entry(id) else { continue }
            apply(entry.sealed(id: id), recordID: recordID(id))
        }
        // 코어에 없는 항목은 봉인하지 못해 보낼 목록에서 빠진다. 그래서 사본을 다 넣은 뒤에 올린다.
        if resendsAll {
            engine?.state.add(pendingRecordZoneChanges: cache.ids().map { .saveRecord(recordID($0)) })
            resendsAll = false
        }
        drainQueue()
    }

    public func drainQueue() {
        queue?.drain { item in
            _ = try handle.core.receiveItem(record: item)
            try cache.store(
                .init(systemFields: cache.entry(item.id)?.systemFields, schema: item.schema, key: item.key, content: item.content),
                for: item.id
            )
            engine?.state.add(pendingRecordZoneChanges: [.saveRecord(recordID(item.id))])
        }
    }

    // VaultEngine.run이 돌려준 효과를 넘기면 바뀐 항목을 보낼 목록에 올린다.
    public func record(effects: [Data]) {
        for data in effects {
            guard let object = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
                let kind = object["effect"] as? String,
                let id = object["id"] as? String
            else { continue }
            switch kind {
            case "put-item":
                engine?.state.add(pendingRecordZoneChanges: [.saveRecord(recordID(id))])
            case "delete-item":
                cache.remove(id)
                for file in files.ids(of: id) { files.remove(file) }
                engine?.state.add(pendingRecordZoneChanges: [
                    .deleteRecord(recordID(id)), .saveRecord(recordID(Self.tombstonePrefix + id)),
                ])
            case "put-device":
                engine?.state.add(pendingRecordZoneChanges: [.saveRecord(recordID(Self.devicePrefix + id))])
            case "remove-device":
                deviceRecords[Self.devicePrefix + id] = nil
                engine?.state.add(pendingRecordZoneChanges: [.deleteRecord(recordID(Self.devicePrefix + id))])
            default: continue
            }
        }
    }

    public func syncNow() async throws {
        try await engine?.fetchChanges()
        pruneTombstones()
        try await engine?.sendChanges()
    }

    // MARK: CKSyncEngineDelegate

    // 프로토콜이 async를 요구한다. 안에서 하는 일은 모두 이 액터 안의 동기 작업이다.
    // swiftlint:disable:next async_without_await
    public func handleEvent(_ event: CKSyncEngine.Event, syncEngine: CKSyncEngine) async {
        switch event {
        case .stateUpdate(let update):
            try? cache.saveState(update.stateSerialization)
        case .accountChange(let change):
            accountChanged(change)
        case .fetchedDatabaseChanges(let changes):
            if changes.deletions.contains(where: { $0.zoneID == zoneID }) {
                cache.removeAll()
            }
        case .fetchedRecordZoneChanges(let changes):
            fetched(changes)
        case .sentRecordZoneChanges(let sent):
            sentChanges(sent, syncEngine: syncEngine)
        default:
            break
        }
    }

    // 같은 DB에 금고가 여럿이면 엔진도 여럿이고, 엔진은 DB의 모든 존 변경을 받는다. 내 존 것만 쓴다.
    private func fetched(_ changes: CKSyncEngine.Event.FetchedRecordZoneChanges) {
        for modification in changes.modifications where modification.record.recordID.zoneID == zoneID {
            receive(modification.record)
        }
        for deletion in changes.deletions where deletion.recordID.zoneID == zoneID {
            let name = deletion.recordID.recordName
            if name.hasPrefix(Self.devicePrefix) {
                deviceRecords[name] = nil
                try? handle.core.forgetDevice(id: String(name.dropFirst(Self.devicePrefix.count)))
                continue
            }
            if sharingRecords.removeValue(forKey: name) != nil {
                continue
            }
            if name.hasPrefix(Self.attachmentPrefix) {
                files.remove(String(name.dropFirst(Self.attachmentPrefix.count)))
                continue
            }
            cache.remove(name)
            try? handle.core.forgetItem(id: name)
        }
    }

    private func sentChanges(_ sent: CKSyncEngine.Event.SentRecordZoneChanges, syncEngine: CKSyncEngine) {
        for record in sent.savedRecords {
            if record.recordType == CloudKitSchema.RecordType.attachment.rawValue {
                storeAttachmentSystemFields(of: record)
            } else {
                try? cache.store(systemFieldsOf: record)
            }
        }
        for failure in sent.failedRecordSaves {
            failed(failure, syncEngine: syncEngine)
        }
    }

    public func nextRecordZoneChangeBatch(
        _ context: CKSyncEngine.SendChangesContext,
        syncEngine: CKSyncEngine
    ) async -> CKSyncEngine.RecordZoneChangeBatch? {
        let pending = syncEngine.state.pendingRecordZoneChanges.filter { context.options.scope.contains($0) }
        return await CKSyncEngine.RecordZoneChangeBatch(pendingChanges: pending) { id in
            await self.outgoing(id)
        }
    }

    // MARK: Records

    private static let tombstonePrefix = "tomb-"
    private static let devicePrefix = "device-"

    func recordID(_ name: String) -> CKRecord.ID {
        CKRecord.ID(recordName: name, zoneID: zoneID)
    }

    private func outgoing(_ id: CKRecord.ID) -> CKRecord? {
        let name = id.recordName
        if name.hasPrefix(Self.tombstonePrefix) {
            let record = CKRecord(recordType: CloudKitSchema.RecordType.tombstone.rawValue, recordID: id)
            record["deletedAt"] = Date.now
            return record
        }
        if name.hasPrefix(Self.devicePrefix) {
            return outgoingDevice(id)
        }
        if name.hasPrefix(Self.attachmentPrefix) {
            return outgoingAttachment(id)
        }
        let previous = cache.entry(name)
        guard let sealed = try? handle.core.sealItem(id: name, previousKey: previous?.key) else {
            engine?.state.remove(pendingRecordZoneChanges: [.saveRecord(id)])
            return nil
        }
        let itemType = CloudKitSchema.RecordType.item.rawValue
        let record = cache.record(for: id) ?? CKRecord(recordType: itemType, recordID: id)
        record["schema"] = Int64(sealed.schema)
        record["key"] = sealed.key
        record["content"] = sealed.content
        try? cache.store(
            .init(systemFields: previous?.systemFields, schema: sealed.schema, key: sealed.key, content: sealed.content),
            for: name
        )
        if let old = previous?.key {
            rekeyAttachments(of: name, from: old, to: sealed.key)
        }
        return record
    }

    private func receive(_ record: CKRecord) {
        let name = record.recordID.recordName
        if record.recordType == CloudKitSchema.RecordType.tombstone.rawValue {
            let id = String(name.dropFirst(Self.tombstonePrefix.count))
            cache.remove(id)
            let deletedAt = (record["deletedAt"] as? Date) ?? record.creationDate ?? .distantPast
            try? handle.core.receiveTombstone(id: id, deletedMs: UInt64(max(0, deletedAt.timeIntervalSince1970 * 1000)))
            return
        }
        if record.recordType == CloudKitSchema.RecordType.device.rawValue {
            receiveDevice(record)
            return
        }
        if Self.sharingTypes.contains(record.recordType) {
            sharingRecords[name] = record
            return
        }
        if record.recordType == CloudKitSchema.RecordType.attachment.rawValue {
            receiveAttachment(record)
            return
        }
        guard record.recordType == CloudKitSchema.RecordType.item.rawValue,
            let key = record["key"] as? Data,
            let content = record["content"] as? Data,
            let schema = record["schema"] as? Int64
        else { return }
        let sealed = SealedItem(id: name, schema: UInt32(clamping: schema), key: key, content: content)
        let entry = RecordCache.Entry(
            systemFields: RecordCache.systemFields(of: record),
            schema: sealed.schema,
            key: key,
            content: content
        )
        try? cache.store(entry, for: name)
        apply(sealed, recordID: record.recordID)
    }

    // 잠겨 있으면 코어가 거절한다. 사본은 캐시에 남았으니 풀린 뒤 loadCache가 다시 넣는다.
    private func apply(_ sealed: SealedItem, recordID: CKRecord.ID) {
        guard let received = try? handle.core.receiveItem(record: sealed) else { return }
        if received.needsUpload {
            engine?.state.add(pendingRecordZoneChanges: [.saveRecord(recordID)])
        }
    }
}

// MARK: Failed saves

extension VaultSync {
    private typealias FailedSave = CKSyncEngine.Event.SentRecordZoneChanges.FailedRecordSave

    private func failed(_ failure: FailedSave, syncEngine: CKSyncEngine) {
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

// MARK: Account

extension VaultSync {
    // 다른 Apple 계정의 레코드가 섞이지 않게, 로그아웃이나 계정 전환이면 사본과 키를 모두 버린다.
    private func accountChanged(_ change: CKSyncEngine.Event.AccountChange) {
        switch change.changeType {
        case .signIn:
            break
        case .signOut, .switchAccounts:
            cache.removeAll()
            try? handle.core.lock()
        @unknown default:
            break
        }
    }
}

// MARK: Devices, tombstones and key rotation

extension VaultSync {
    // 최신 판을 받은 뒤 교체한다. 새 KeyBundle을 저장한 다음에 레코드를 보내야 다른 기기가 새 레코드를 열 수 있다.
    public func rotateVaultKey(rootKey: Data, account: String, saveBundle: @Sendable (Data) async throws -> Void) async throws {
        try await engine?.fetchChanges()
        let now = UInt64(Date.now.timeIntervalSince1970 * 1000)
        let rotated = try handle.core.rotateVaultKey(rootKey: rootKey, account: account, nowMs: now)
        try await saveBundle(rotated.bundle)
        for item in rotated.items {
            if let old = cache.entry(item.id)?.key {
                rekeyAttachments(of: item.id, from: old, to: item.key)
            }
            let entry = RecordCache.Entry(
                systemFields: cache.entry(item.id)?.systemFields,
                schema: item.schema,
                key: item.key,
                content: item.content
            )
            try cache.store(entry, for: item.id)
        }
        let saves =
            rotated.items.map { CKSyncEngine.PendingRecordZoneChange.saveRecord(recordID($0.id)) }
            + rotated.devices.map { CKSyncEngine.PendingRecordZoneChange.saveRecord(recordID(Self.devicePrefix + $0.id)) }
        engine?.state.add(pendingRecordZoneChanges: saves)
        try await engine?.sendChanges()
    }

    // 30일 지난 묘비는 레코드째 지운다. 그보다 오래 꺼져 있던 기기의 수정은 다시 살아날 수 있다.
    private func pruneTombstones() {
        let now = UInt64(Date.now.timeIntervalSince1970 * 1000)
        guard let expired = try? handle.core.pruneTombstones(nowMs: now), !expired.isEmpty else { return }
        let deletions = expired.map { CKSyncEngine.PendingRecordZoneChange.deleteRecord(recordID(Self.tombstonePrefix + $0)) }
        engine?.state.add(pendingRecordZoneChanges: deletions)
    }

    private func outgoingDevice(_ id: CKRecord.ID) -> CKRecord? {
        let name = id.recordName
        guard let sealed = try? handle.core.sealDevice(id: String(name.dropFirst(Self.devicePrefix.count))) else {
            engine?.state.remove(pendingRecordZoneChanges: [.saveRecord(id)])
            return nil
        }
        let record = deviceRecords[name] ?? CKRecord(recordType: CloudKitSchema.RecordType.device.rawValue, recordID: id)
        record["layout"] = Int64(1)
        record["sealed"] = sealed
        deviceRecords[name] = record
        return record
    }

    private func receiveDevice(_ record: CKRecord) {
        let name = record.recordID.recordName
        deviceRecords[name] = record
        if let sealed = record["sealed"] as? Data {
            try? handle.core.receiveDevice(id: String(name.dropFirst(Self.devicePrefix.count)), sealed: sealed)
        }
    }
}
#endif
