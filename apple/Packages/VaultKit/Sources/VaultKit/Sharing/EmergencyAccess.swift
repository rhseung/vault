#if !os(watchOS)
import CloudKit
import Foundation
import Observation
import OSLog
import VaultCore

private let log = Logger(subsystem: "me.rhseung.vault", category: "emergency")

public typealias MemberIdentity = VaultCore.MemberIdentity
public typealias EmergencyState = VaultCore.EmergencyState

public enum EmergencyError: Error, Equatable {
    case unknownContact
    case noParticipant
    case notReleased
}

// 비상 접근(product.md 8절). 연락인 한 명 = 내 개인 DB의 emergency- 존 하나를 그 사람과 공유한다.
// 연락인이 서명한 요청을 쓰면, 대기 시간 안에 내가 거절하지 않는 한 내 기기가 개인 금고 존을 읽기 전용으로 공유하고
// 금고 키를 ShareKey로 봉인해 넣는다. 서버가 없으니 내 기기 중 하나가 켜져 있어야 넘어간다.
@MainActor
@Observable
public final class EmergencyAccess {
    public struct Contact: Identifiable, Equatable {
        public let id: String
        public let fingerprint: String
        public let keys: PublicKeys
        public let waitHours: Int
        public let state: EmergencyState
        public let released: Bool

        public init(id: String, fingerprint: String, keys: PublicKeys, waitHours: Int, state: EmergencyState, released: Bool) {
            self.id = id
            self.fingerprint = fingerprint
            self.keys = keys
            self.waitHours = waitHours
            self.state = state
            self.released = released
        }
    }

    // 나를 비상 연락인으로 둔 사람 쪽에서 본 것.
    public struct Grantor: Identifiable, Equatable {
        public let id: String
        public let fingerprint: String
        public let keys: PublicKeys
        public let waitHours: Int
        public let state: EmergencyState
        public let shareURL: URL?

        public init(id: String, fingerprint: String, keys: PublicKeys, waitHours: Int, state: EmergencyState, shareURL: URL?) {
            self.id = id
            self.fingerprint = fingerprint
            self.keys = keys
            self.waitHours = waitHours
            self.state = state
            self.shareURL = shareURL
        }
    }

    public static let waitChoices = [24, 48, 72, 168]

    public private(set) var contacts: [Contact] = []
    public private(set) var grantors: [Grantor] = []

    let personal: VaultEngine
    let container: CKContainer
    weak var shared: SharedVaults?
    private let ownerPins: SenderPins
    private var watcher: Task<Void, Never>?
    var grantorZones: [String: CKRecordZone.ID] = [:]

    init(personal: VaultEngine, container: CKContainer, directory: URL) {
        self.personal = personal
        self.container = container
        ownerPins = SenderPins(file: directory.appending(path: "emergency-owners.plist"))
    }

    public func inviteCode() throws -> String {
        try personal.core.identity().inviteCode
    }

    public func safetyNumber(with keys: PublicKeys) throws -> String {
        try sharedSafetyNumber(mine: try personal.core.identity().keys, theirs: keys)
    }

    public func contact(fromInvite code: String) throws -> MemberIdentity {
        try memberFromInvite(code: code)
    }

    // 주인: 번호를 맞춰 본 사람을 연락인으로 둔다. 돌려준 CKShare를 초대 링크로 보낸다.
    public func add(_ contact: MemberIdentity, waitHours: Int) async throws -> CKShare {
        let zoneID = CKRecordZone.ID(zoneName: CloudKitSchema.emergencyZonePrefix + SharedVaults.newVaultID())
        _ = try await container.privateCloudDatabase.modifyRecordZones(saving: [CKRecordZone(zoneID: zoneID)], deleting: [])
        let me = try personal.core.identity()
        let grant = CKRecord(recordType: Kind.grant.rawValue, recordID: CKRecord.ID(recordName: Name.grant, zoneID: zoneID))
        grant["ownerExchangeKey"] = me.keys.exchange
        grant["ownerSigningKey"] = me.keys.signing
        grant["contactExchangeKey"] = contact.keys.exchange
        grant["contactSigningKey"] = contact.keys.signing
        grant["waitHours"] = Int64(waitHours)
        let share = CKShare(recordZoneID: zoneID)
        share[CKShare.SystemFieldKey.title] = "비상 연락인"
        share.publicPermission = .none
        _ = try await container.privateCloudDatabase.modifyRecords(saving: [grant, share], deleting: [])
        await refresh()
        return share
    }

    public func share(of contact: Contact) async throws -> CKShare {
        let id = CKRecord.ID(recordName: CKRecordNameZoneWideShare, zoneID: CKRecordZone.ID(zoneName: contact.id))
        guard let share = try await container.privateCloudDatabase.record(for: id) as? CKShare else {
            throw EmergencyError.unknownContact
        }
        return share
    }

    public func setWait(_ hours: Int, for contact: Contact) async throws {
        let zoneID = CKRecordZone.ID(zoneName: contact.id)
        let grant = try await container.privateCloudDatabase.record(for: CKRecord.ID(recordName: Name.grant, zoneID: zoneID))
        grant["waitHours"] = Int64(hours)
        _ = try await container.privateCloudDatabase.modifyRecords(saving: [grant], deleting: [], savePolicy: .allKeys)
        await refresh()
    }

    public func deny(_ contact: Contact) async throws {
        let zoneID = CKRecordZone.ID(zoneName: contact.id)
        let now = Self.nowMs()
        let denial = CKRecord(recordType: Kind.denial.rawValue, recordID: CKRecord.ID(recordName: Name.denial, zoneID: zoneID))
        denial["deniedAt"] = Int64(now)
        denial["signature"] = try personal.core.signEmergencyDenial(zone: contact.id, deniedAtMs: now)
        _ = try await container.privateCloudDatabase.modifyRecords(saving: [denial], deleting: [], savePolicy: .allKeys)
        await refresh()
    }

    // 주인: 연락인을 지운다. 이미 넘긴 뒤라면 개인 금고 공유에서도 뺀다. 받아 간 사본은 금고 키를 바꿔야 막힌다.
    public func remove(_ contact: Contact) async throws {
        if contact.released, let participant = try? await participantID(in: contact.id) {
            let share = try await personalShare()
            if let found = share.participants.first(where: { $0.userIdentity.userRecordID == participant }) {
                share.removeParticipant(found)
                _ = try await container.privateCloudDatabase.modifyRecords(saving: [share], deleting: [])
            }
        }
        _ = try await container.privateCloudDatabase.modifyRecordZones(saving: [], deleting: [CKRecordZone.ID(zoneName: contact.id)])
        await refresh()
    }

    // 연락인: 주인과 번호를 맞춰 본 뒤 요청한다. 그 번호를 기억해 두었다가 금고 키가 오면 묻지 않고 받는다.
    public func request(_ grantor: Grantor) async throws {
        ownerPins.pin(grantor.keys, for: grantor.id)
        guard let zoneID = grantorZones[grantor.id] else { throw EmergencyError.unknownContact }
        let now = Self.nowMs()
        let id = CKRecord.ID(recordName: Name.request, zoneID: zoneID)
        let request = CKRecord(recordType: Kind.request.rawValue, recordID: id)
        request["requestedAt"] = Int64(now)
        request["signature"] = try personal.core.signEmergencyRequest(zone: grantor.id, requestedAtMs: now)
        _ = try await container.sharedCloudDatabase.modifyRecords(saving: [request], deleting: [], savePolicy: .allKeys)
        await refresh()
    }

    // 연락인: 넘겨받은 개인 금고 공유를 받고, 번호를 맞춰 본 주인의 키를 그 금고의 발신자로 고정한다.
    public func open(_ grantor: Grantor) async throws {
        guard let url = grantor.shareURL, let owner = ownerPins.pinned(grantor.id) else { throw EmergencyError.notReleased }
        let metadata = try await container.shareMetadata(for: url)
        try await shared?.accept(metadata, trusting: owner)
    }

    public func refresh() async {
        do {
            contacts = try await loadContacts()
            grantors = try await loadGrantors()
            for contact in contacts where contact.state == .due && !contact.released {
                try await release(contact)
            }
            if contacts.contains(where: { $0.state == .due && !$0.released }) {
                contacts = try await loadContacts()
            }
        } catch {
            log.error("emergency refresh failed: \(String(describing: error), privacy: .public)")
        }
        watch()
    }

    public func lockDown() {
        watcher?.cancel()
        watcher = nil
        contacts = []
        grantors = []
    }

    // 대기 시간이 지났는지는 앱이 켜져 있는 동안 주기적으로 본다.
    private func watch() {
        guard watcher == nil else { return }
        watcher = Task { [weak self] in
            while !Task.isCancelled {
                try? await Task.sleep(for: .seconds(15 * 60))
                await self?.refresh()
            }
        }
    }

    nonisolated static func nowMs() -> UInt64 {
        UInt64(max(0, Date.now.timeIntervalSince1970 * 1000))
    }
}
#endif
