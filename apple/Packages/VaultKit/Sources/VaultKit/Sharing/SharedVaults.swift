#if !os(watchOS)
import CloudKit
import Foundation
import Observation
import OSLog
import VaultCore

private let log = Logger(subsystem: "me.rhseung.vault", category: "sharing")

public typealias PublicKeys = VaultCore.PublicKeys

public enum SharedVaultError: Error, Equatable {
    case notOwner
    case noShareKey
    case unknownVault
    // 금고 키를 보낸 사람이 전에 번호를 확인한 사람과 다르다. 다시 확인해야 받는다.
    case senderChanged
}

// 가족·팀 금고(architecture.md 6.4). 금고 하나 = CloudKit 존 하나를 존 전체 CKShare로 공유한다.
// 금고 키는 구성원마다 ShareKey 레코드로 봉인하고, 처음 한 번은 두 사람이 안전 번호를 맞춰 본 뒤에만 보내고 받는다.
@MainActor
@Observable
public final class SharedVaults {
    public struct Member: Identifiable, Equatable {
        public let id: String
        public let fingerprint: String
        public let keys: PublicKeys
        public let hasKey: Bool
        public let isMe: Bool
        public let isOwner: Bool

        public init(id: String, fingerprint: String, keys: PublicKeys, hasKey: Bool, isMe: Bool, isOwner: Bool) {
            self.id = id
            self.fingerprint = fingerprint
            self.keys = keys
            self.hasKey = hasKey
            self.isMe = isMe
            self.isOwner = isOwner
        }
    }

    public struct Vault: Identifiable, Equatable {
        public let id: String
        public let name: String
        public let scope: VaultScope
        public let members: [Member]
        // 구성원 쪽: 금고 키 봉투가 와 있는데 아직 보낸 사람 번호를 확인하지 않았다.
        public let pendingKey: PublicKeys?
        public let isOpen: Bool

        public var isOwner: Bool { scope == .sharedByMe }

        public init(id: String, name: String, scope: VaultScope, members: [Member], pendingKey: PublicKeys?, isOpen: Bool) {
            self.id = id
            self.name = name
            self.scope = scope
            self.members = members
            self.pendingKey = pendingKey
            self.isOpen = isOpen
        }
    }

    public private(set) var vaults: [Vault] = [] {
        didSet { onChange(vaults) }
    }
    public private(set) var failure: String?
    // 열린 공유 금고가 바뀌면 목록 화면의 금고 고르기를 다시 채운다.
    public var onChange: @MainActor ([Vault]) -> Void = { _ in }

    private let personal: VaultEngine
    private let session: VaultSession
    private let container: CKContainer
    private let device: String
    private let directory: URL
    private var engines: [String: VaultEngine] = [:]
    private var syncs: [String: VaultSync] = [:]
    private let pins: SenderPins

    public init(personal: VaultEngine, session: VaultSession, container: CKContainer, device: String, directory: URL) {
        self.personal = personal
        self.session = session
        self.container = container
        self.device = device
        self.directory = directory
        pins = SenderPins(file: directory.appending(path: "shared-senders.plist"))
    }

    public func engine(for vault: String) -> VaultEngine? {
        engines[vault]
    }

    public func sync(for vault: String) -> VaultSync? {
        syncs[vault]
    }

    // 잠금을 푼 뒤 부른다. 내 개인 DB의 다른 금고 존(내가 만든 공유)과 공유 DB의 존(받은 공유)을 찾아 엔진을 붙인다.
    public func discover() async {
        do {
            let personalZone = CloudKitSchema.zoneName(vault: try personal.vaultName())
            for zone in try await container.privateCloudDatabase.allRecordZones()
            where zone.zoneID.zoneName.hasPrefix(CloudKitSchema.zonePrefix) && zone.zoneID.zoneName != personalZone {
                try attach(zone.zoneID, scope: .sharedByMe)
            }
            for zone in try await container.sharedCloudDatabase.allRecordZones()
            where zone.zoneID.zoneName.hasPrefix(CloudKitSchema.zonePrefix) {
                try attach(zone.zoneID, scope: .sharedWithMe(owner: zone.zoneID.ownerName))
            }
            for sync in syncs.values {
                try? await sync.syncNow()
            }
            try await announceMyself()
            try await acceptKnownSenders()
            await refresh()
            failure = nil
        } catch {
            log.error("discover failed: \(String(describing: error), privacy: .public)")
            failure = "공유 금고를 불러오지 못함"
        }
    }

    // 새 공유 금고: 금고 키를 KeyBundle에 먼저 넣고 저장한 다음 존, 이름, 내 구성원 레코드, CKShare 순으로 만든다.
    public func create(name: String) async throws -> CKShare {
        let id = Self.newVaultID()
        let engine = VaultEngine(device: device, vault: id, sharingKeysWith: personal)
        try await session.resealBundle { root, account in
            try engine.core.createSharedVault(rootKey: root, account: account)
        }
        let zoneID = CKRecordZone.ID(zoneName: CloudKitSchema.zoneName(vault: id))
        _ = try await container.privateCloudDatabase.modifyRecordZones(saving: [CKRecordZone(zoneID: zoneID)], deleting: [])
        let sync = try attach(zoneID, scope: .sharedByMe, engine: engine)
        try await sync.save(sharing: [try infoRecord(name: name, engine: engine, zoneID: zoneID), try memberRecord(zoneID: zoneID)])
        let share = CKShare(recordZoneID: zoneID)
        share[CKShare.SystemFieldKey.title] = name
        share.publicPermission = .none
        _ = try await container.privateCloudDatabase.modifyRecords(saving: [share], deleting: [])
        await refresh()
        return share
    }

    public func share(of vault: String) async throws -> CKShare {
        guard let sync = syncs[vault] else { throw SharedVaultError.unknownVault }
        let id = CKRecord.ID(recordName: CKRecordNameZoneWideShare, zoneID: await sync.zone)
        guard let share = try await container.privateCloudDatabase.record(for: id) as? CKShare else {
            throw SharedVaultError.unknownVault
        }
        return share
    }

    // 초대 링크를 연 사람의 앱이 부른다. 받은 뒤 내 공개키를 구성원 레코드로 올려 주인이 번호를 맞춰 볼 수 있게 한다.
    public func accept(_ metadata: CKShare.Metadata) async throws {
        _ = try await container.accept([metadata])
        await discover()
    }

    public func myIdentity() throws -> MemberIdentity {
        try personal.core.identity()
    }

    public func safetyNumber(with keys: PublicKeys) throws -> String {
        try sharedSafetyNumber(mine: try myIdentity().keys, theirs: keys)
    }

    // 주인: 번호를 맞춰 본 구성원에게 금고 키를 보낸다.
    public func grant(_ member: Member, in vault: String) async throws {
        guard let engine = engines[vault], let sync = syncs[vault], isOwner(vault) else { throw SharedVaultError.notOwner }
        try await sync.save(sharing: [try shareKeyRecord(for: member.keys, engine: engine, zoneID: await sync.zone)])
        await refresh()
    }

    // 구성원: 금고 키를 보낸 사람(주인)과 번호를 맞춰 본 뒤 받는다. 그 사람 키를 기억해 두고, 키가 바뀌어도 같은 사람이면 묻지 않는다.
    public func acceptKey(in vault: String) async throws {
        guard let found = await pendingShareKey(in: vault) else { throw SharedVaultError.noShareKey }
        pins.pin(found.sender, for: vault)
        try await take(found, vault: vault)
        await refresh()
    }

    // 주인: 내보낸 사람은 CKShare에서 빼고, 금고 키를 바꾼 뒤 남은 사람에게 새 키를 보낸다.
    // 금고 키를 바꾸지 않으면 내보낸 사람이 받아 둔 옛 키로 이후 레코드도 열 수 있다.
    public func remove(_ member: Member, from vault: String) async throws {
        guard let engine = engines[vault], let sync = syncs[vault], isOwner(vault) else { throw SharedVaultError.notOwner }
        let share = try await share(of: vault)
        let records = await sync.sharing()
        if let creator = records.first(where: { $0.recordID.recordName == member.id })?.creatorUserRecordID,
            let participant = share.participants.first(where: { $0.userIdentity.userRecordID == creator })
        {
            share.removeParticipant(participant)
            _ = try await container.privateCloudDatabase.modifyRecords(saving: [share], deleting: [])
        }
        let shareKeyName = Self.shareKeyName(memberRecord: member.id)
        try await sync.save(sharing: [], deleting: [member.id, shareKeyName])
        let (root, account) = try session.rootKeyAndAccount()
        try await sync.rotateVaultKey(rootKey: root, account: account) { sealed in
            try await self.session.saveRotatedBundle(sealed)
        }
        let zoneID = await sync.zone
        let remaining = members(of: vault, in: await sync.sharing()).filter { $0.hasKey && !$0.isMe }
        try await sync.save(sharing: try remaining.map { try shareKeyRecord(for: $0.keys, engine: engine, zoneID: zoneID) })
        await refresh()
    }

    // 구성원: 공유에서 나가고 그 금고 키를 내 KeyBundle에서 뺀다. 주인이 금고 키를 바꾸면 남은 사본도 더는 못 연다.
    public func leave(_ vault: String) async throws {
        guard let engine = engines[vault], let sync = syncs[vault] else { throw SharedVaultError.unknownVault }
        let zoneID = await sync.zone
        if isOwner(vault) {
            _ = try await container.privateCloudDatabase.modifyRecordZones(saving: [], deleting: [zoneID])
        } else {
            let shareID = CKRecord.ID(recordName: CKRecordNameZoneWideShare, zoneID: zoneID)
            _ = try await container.sharedCloudDatabase.modifyRecords(saving: [], deleting: [shareID])
        }
        if engine.core.hasVaultKey() {
            try await session.resealBundle { root, account in
                try engine.core.forgetSharedVault(rootKey: root, account: account)
            }
        }
        RecordCache(directory: cacheDirectory(vault)).removeAll()
        engines[vault] = nil
        syncs[vault] = nil
        pins.forget(vault)
        await refresh()
    }

    public func lockDown() {
        vaults = []
    }
}

// MARK: Records

extension SharedVaults {
    static func newVaultID() -> String {
        UUID().uuidString.replacingOccurrences(of: "-", with: "").lowercased()
    }

    static func shareKeyName(memberRecord: String) -> String {
        "sharekey-" + memberRecord.dropFirst("member-".count)
    }

    @discardableResult
    private func attach(_ zoneID: CKRecordZone.ID, scope: VaultScope, engine existing: VaultEngine? = nil) throws -> VaultSync {
        let vault = String(zoneID.zoneName.dropFirst(CloudKitSchema.zonePrefix.count))
        if let sync = syncs[vault] { return sync }
        let engine = existing ?? VaultEngine(device: device, vault: vault, sharingKeysWith: personal)
        let cache = RecordCache(directory: cacheDirectory(vault))
        let sync = try VaultSync(engine: engine, cache: cache, queue: nil, container: container, scope: scope)
        engines[vault] = engine
        syncs[vault] = sync
        Task {
            await sync.start()
            await sync.loadCache()
        }
        return sync
    }

    private func cacheDirectory(_ vault: String) -> URL {
        directory.appending(path: "Shared", directoryHint: .isDirectory).appending(path: vault, directoryHint: .isDirectory)
    }

    private func isOwner(_ vault: String) -> Bool {
        vaults.first { $0.id == vault }?.isOwner ?? false
    }

    private func infoRecord(name: String, engine: VaultEngine, zoneID: CKRecordZone.ID) throws -> CKRecord {
        let id = CKRecord.ID(recordName: vaultInfoRecord(), zoneID: zoneID)
        let record = CKRecord(recordType: CloudKitSchema.RecordType.vaultInfo.rawValue, recordID: id)
        record["layout"] = Int64(1)
        record["sealed"] = try engine.core.sealVaultInfo(name: name)
        return record
    }

    private func memberRecord(zoneID: CKRecordZone.ID) throws -> CKRecord {
        let me = try myIdentity()
        let id = CKRecord.ID(recordName: me.record, zoneID: zoneID)
        let record = CKRecord(recordType: CloudKitSchema.RecordType.member.rawValue, recordID: id)
        record["exchangeKey"] = me.keys.exchange
        record["signingKey"] = me.keys.signing
        return record
    }

    private func shareKeyRecord(for keys: PublicKeys, engine: VaultEngine, zoneID: CKRecordZone.ID) throws -> CKRecord {
        let granted = try engine.core.grantSharedKey(member: keys)
        let me = try myIdentity()
        let record = CKRecord(
            recordType: CloudKitSchema.RecordType.shareKey.rawValue,
            recordID: CKRecord.ID(recordName: granted.record, zoneID: zoneID)
        )
        record["layout"] = Int64(1)
        record["sealed"] = granted.sealed
        record["fromExchangeKey"] = me.keys.exchange
        record["fromSigningKey"] = me.keys.signing
        return record
    }

    // 받은 공유마다 내 구성원 레코드가 있어야 주인이 번호를 맞춰 볼 수 있다.
    private func announceMyself() async throws {
        let me = try myIdentity()
        for (_, sync) in syncs {
            let names = Set(await sync.sharing().map(\.recordID.recordName))
            guard !names.contains(me.record) else { continue }
            try await sync.save(sharing: [try memberRecord(zoneID: await sync.zone)])
        }
    }

    private struct PendingShareKey {
        let sealed: Data
        let sender: PublicKeys
    }

    private func pendingShareKey(in vault: String) async -> PendingShareKey? {
        guard let sync = syncs[vault], let me = try? myIdentity() else { return nil }
        let name = Self.shareKeyName(memberRecord: me.record)
        guard let record = await sync.sharing().first(where: { $0.recordID.recordName == name }),
            let sealed = record["sealed"] as? Data,
            let exchange = record["fromExchangeKey"] as? Data,
            let signing = record["fromSigningKey"] as? Data
        else { return nil }
        return PendingShareKey(sealed: sealed, sender: PublicKeys(exchange: exchange, signing: signing))
    }

    // 전에 번호를 맞춘 사람이 보낸 봉투면 묻지 않고 받는다. 주인이 금고 키를 바꾼 뒤가 이 경우다.
    private func acceptKnownSenders() async throws {
        for vault in syncs.keys {
            guard let found = await pendingShareKey(in: vault), pins.pinned(vault) == found.sender else { continue }
            try await take(found, vault: vault)
        }
    }

    private func take(_ found: PendingShareKey, vault: String) async throws {
        guard let engine = engines[vault], let sync = syncs[vault] else { throw SharedVaultError.unknownVault }
        let now = UInt64(max(0, Date.now.timeIntervalSince1970 * 1000))
        try await session.resealBundle { root, account in
            try engine.core.acceptSharedKey(rootKey: root, account: account, sealed: found.sealed, sender: found.sender, nowMs: now)
        }
        try await sync.refetchAll()
    }

    private func members(of vault: String, in records: [CKRecord]) -> [Member] {
        let me = try? myIdentity()
        let shareKeys = Set(
            records.filter { $0.recordType == CloudKitSchema.RecordType.shareKey.rawValue }.map(\.recordID.recordName)
        )
        let owner = records.first { $0.recordType == CloudKitSchema.RecordType.vaultInfo.rawValue }?.creatorUserRecordID
        return records.compactMap { record -> Member? in
            guard record.recordType == CloudKitSchema.RecordType.member.rawValue,
                let exchange = record["exchangeKey"] as? Data,
                let signing = record["signingKey"] as? Data
            else { return nil }
            let keys = PublicKeys(exchange: exchange, signing: signing)
            guard let identity = try? memberIdentity(keys: keys) else { return nil }
            let name = record.recordID.recordName
            return Member(
                id: name,
                fingerprint: identity.fingerprint,
                keys: keys,
                hasKey: shareKeys.contains(Self.shareKeyName(memberRecord: name)),
                isMe: identity.record == me?.record,
                isOwner: owner != nil && record.creatorUserRecordID == owner
            )
        }
        .sorted { ($0.isOwner ? 0 : 1, $0.fingerprint) < ($1.isOwner ? 0 : 1, $1.fingerprint) }
    }

    private func refresh() async {
        var next: [Vault] = []
        for (vault, sync) in syncs {
            let records = await sync.sharing()
            let engine = engines[vault]
            let open = engine?.core.hasVaultKey() ?? false
            let name =
                records.first { $0.recordType == CloudKitSchema.RecordType.vaultInfo.rawValue }
                .flatMap { $0["sealed"] as? Data }
                .flatMap { open ? try? engine?.core.openVaultInfo(sealed: $0) : nil }
            let zone = await sync.zone
            let scope: VaultScope = zone.ownerName == CKCurrentUserDefaultName ? .sharedByMe : .sharedWithMe(owner: zone.ownerName)
            let pending = open ? nil : await pendingShareKey(in: vault)?.sender
            next.append(
                Vault(
                    id: vault,
                    name: name ?? "공유 금고",
                    scope: scope,
                    members: members(of: vault, in: records),
                    pendingKey: pending,
                    isOpen: open
                )
            )
        }
        vaults = next.sorted { $0.name.localizedStandardCompare($1.name) == .orderedAscending }
    }
}

// 구성원이 번호를 맞춰 본 금고 키 발신자. 공개키만 담는다.
struct SenderPins {
    let file: URL

    func pinned(_ vault: String) -> PublicKeys? {
        guard let entry = load()[vault] else { return nil }
        return PublicKeys(exchange: entry.exchange, signing: entry.signing)
    }

    func pin(_ keys: PublicKeys, for vault: String) {
        var all = load()
        all[vault] = Entry(exchange: keys.exchange, signing: keys.signing)
        save(all)
    }

    func forget(_ vault: String) {
        var all = load()
        all[vault] = nil
        save(all)
    }

    private struct Entry: Codable {
        let exchange: Data
        let signing: Data
    }

    private func load() -> [String: Entry] {
        guard let data = try? Data(contentsOf: file) else { return [:] }
        return (try? PropertyListDecoder().decode([String: Entry].self, from: data)) ?? [:]
    }

    private func save(_ all: [String: Entry]) {
        try? FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
        try? PropertyListEncoder().encode(all).write(to: file, options: .atomic)
    }
}
#endif
