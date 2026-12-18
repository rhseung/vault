#if !os(watchOS)
    import CloudKit
    import Foundation
    import VaultCore

    // UniFFI 객체는 안에서 Mutex로 지키므로 여러 스레드에서 불러도 된다.
    struct CoreHandle: @unchecked Sendable {
        let core: Core
    }

    public actor VaultSync: CKSyncEngineDelegate {
        private let handle: CoreHandle
        private let cache: RecordCache
        private let queue: PendingQueue?
        private let database: CKDatabase
        private let zoneID: CKRecordZone.ID
        private var engine: CKSyncEngine?

        public init(engine: VaultEngine, cache: RecordCache, queue: PendingQueue?, container: CKContainer) throws {
            handle = CoreHandle(core: engine.core)
            self.cache = cache
            self.queue = queue
            database = container.privateCloudDatabase
            zoneID = CKRecordZone.ID(zoneName: CloudKitSchema.zoneName(vault: try engine.core.vaultName()))
        }

        public func start() {
            guard engine == nil else { return }
            let configuration = CKSyncEngine.Configuration(
                database: database,
                stateSerialization: cache.loadState(),
                delegate: self
            )
            let engine = CKSyncEngine(configuration)
            engine.state.add(pendingDatabaseChanges: [.saveZone(CKRecordZone(zoneID: zoneID))])
            self.engine = engine
        }

        // 잠금을 푼 직후에 부른다. 오프라인이어도 마지막 사본으로 쓸 수 있다.
        public func loadCache() {
            for id in cache.ids() {
                guard let entry = cache.entry(id) else { continue }
                apply(entry.sealed(id: id), recordID: recordID(id))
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
                    engine?.state.add(pendingRecordZoneChanges: [
                        .deleteRecord(recordID(id)), .saveRecord(recordID(Self.tombstonePrefix + id)),
                    ])
                default: continue
                }
            }
        }

        public func syncNow() async throws {
            try await engine?.fetchChanges()
            try await engine?.sendChanges()
        }

        // MARK: CKSyncEngineDelegate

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
                for modification in changes.modifications {
                    receive(modification.record)
                }
                for deletion in changes.deletions {
                    cache.remove(deletion.recordID.recordName)
                    try? handle.core.forgetItem(id: deletion.recordID.recordName)
                }
            case .sentRecordZoneChanges(let sent):
                for record in sent.savedRecords {
                    try? cache.store(systemFieldsOf: record)
                }
                for failure in sent.failedRecordSaves {
                    failed(failure, syncEngine: syncEngine)
                }
            default:
                break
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

        private func recordID(_ name: String) -> CKRecord.ID {
            CKRecord.ID(recordName: name, zoneID: zoneID)
        }

        private func outgoing(_ id: CKRecord.ID) -> CKRecord? {
            let name = id.recordName
            if name.hasPrefix(Self.tombstonePrefix) {
                let record = CKRecord(recordType: CloudKitSchema.RecordType.tombstone.rawValue, recordID: id)
                record["deletedAt"] = Date.now
                return record
            }
            let previous = cache.entry(name)
            guard let sealed = try? handle.core.sealItem(id: name, previousKey: previous?.key) else {
                engine?.state.remove(pendingRecordZoneChanges: [.saveRecord(id)])
                return nil
            }
            let record =
                cache.record(for: id) ?? CKRecord(recordType: CloudKitSchema.RecordType.item.rawValue, recordID: id)
            record["schema"] = Int64(sealed.schema)
            record["key"] = sealed.key
            record["content"] = sealed.content
            try? cache.store(
                .init(systemFields: previous?.systemFields, schema: sealed.schema, key: sealed.key, content: sealed.content),
                for: name
            )
            return record
        }

        private func receive(_ record: CKRecord) {
            let name = record.recordID.recordName
            if record.recordType == CloudKitSchema.RecordType.tombstone.rawValue {
                let id = String(name.dropFirst(Self.tombstonePrefix.count))
                cache.remove(id)
                try? handle.core.forgetItem(id: id)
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

        private func failed(_ failure: CKSyncEngine.Event.SentRecordZoneChanges.FailedRecordSave, syncEngine: CKSyncEngine) {
            let id = failure.record.recordID
            switch failure.error.code {
            case .serverRecordChanged:
                if let server = failure.error.serverRecord {
                    receive(server)
                }
                syncEngine.state.add(pendingRecordZoneChanges: [.saveRecord(id)])
            case .zoneNotFound:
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
#endif
