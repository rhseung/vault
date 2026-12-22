#if !os(watchOS)
import CloudKit
import Foundation
import VaultCore

extension EmergencyAccess {
    enum Kind: String {
        case grant = "EmergencyGrant"
        case request = "EmergencyRequest"
        case denial = "EmergencyDenial"
        case release = "EmergencyRelease"
    }

    enum Name {
        static let grant = "grant"
        static let request = "request"
        static let denial = "denial"
        static let release = "release"
    }

    private struct Zone {
        let id: String
        let owner: PublicKeys
        let contact: PublicKeys
        let waitHours: Int
        let requestedAt: UInt64?
        let deniedAt: UInt64?
        let shareURL: URL?

        var state: EmergencyState {
            emergencyState(
                requestedAtMs: requestedAt,
                deniedAtMs: deniedAt,
                waitHours: UInt32(max(0, waitHours)),
                nowMs: EmergencyAccess.nowMs()
            )
        }
    }

    func loadContacts() async throws -> [Contact] {
        let database = container.privateCloudDatabase
        var out: [Contact] = []
        for zone in try await database.allRecordZones() where zone.zoneID.zoneName.hasPrefix(CloudKitSchema.emergencyZonePrefix) {
            guard let found = try await read(zone.zoneID, in: database) else { continue }
            out.append(
                Contact(
                    id: found.id,
                    fingerprint: try memberIdentity(keys: found.contact).fingerprint,
                    keys: found.contact,
                    waitHours: found.waitHours,
                    state: found.state,
                    released: found.shareURL != nil
                )
            )
        }
        return out.sorted { $0.fingerprint < $1.fingerprint }
    }

    func loadGrantors() async throws -> [Grantor] {
        let database = container.sharedCloudDatabase
        var out: [Grantor] = []
        var zones: [String: CKRecordZone.ID] = [:]
        for zone in try await database.allRecordZones() where zone.zoneID.zoneName.hasPrefix(CloudKitSchema.emergencyZonePrefix) {
            guard let found = try await read(zone.zoneID, in: database) else { continue }
            zones[found.id] = zone.zoneID
            out.append(
                Grantor(
                    id: found.id,
                    fingerprint: try memberIdentity(keys: found.owner).fingerprint,
                    keys: found.owner,
                    waitHours: found.waitHours,
                    state: found.state,
                    shareURL: found.shareURL
                )
            )
        }
        grantorZones = zones
        return out.sorted { $0.fingerprint < $1.fingerprint }
    }

    // 요청은 연락인의, 거절은 주인의 서명이 맞을 때만 센다. 공유 존에는 두 사람 모두 쓸 수 있어서다.
    private func read(_ zoneID: CKRecordZone.ID, in database: CKDatabase) async throws -> Zone? {
        let records = try await allRecords(in: zoneID, database: database)
        func named(_ name: String) -> CKRecord? { records.first { $0.recordID.recordName == name } }
        guard let grant = named(Name.grant),
            let ownerExchange = grant["ownerExchangeKey"] as? Data,
            let ownerSigning = grant["ownerSigningKey"] as? Data,
            let contactExchange = grant["contactExchangeKey"] as? Data,
            let contactSigning = grant["contactSigningKey"] as? Data
        else { return nil }
        let id = zoneID.zoneName
        let owner = PublicKeys(exchange: ownerExchange, signing: ownerSigning)
        let contact = PublicKeys(exchange: contactExchange, signing: contactSigning)
        let requestedAt = Self.signedTime(named(Name.request), field: "requestedAt") {
            emergencyRequestIsValid(zone: id, requestedAtMs: $0, signature: $1, contact: contact)
        }
        let deniedAt = Self.signedTime(named(Name.denial), field: "deniedAt") {
            emergencyDenialIsValid(zone: id, deniedAtMs: $0, signature: $1, owner: owner)
        }
        let shareURL = (named(Name.release)?["shareURL"] as? Data).flatMap { String(bytes: $0, encoding: .utf8) }.flatMap(URL.init(string:))
        return Zone(
            id: id,
            owner: owner,
            contact: contact,
            waitHours: Int(grant["waitHours"] as? Int64 ?? 48),
            requestedAt: requestedAt,
            deniedAt: deniedAt,
            shareURL: shareURL
        )
    }

    private static func signedTime(_ record: CKRecord?, field: String, valid: (UInt64, Data) -> Bool) -> UInt64? {
        guard let record, let at = record[field] as? Int64, at >= 0, let signature = record["signature"] as? Data,
            valid(UInt64(at), signature)
        else { return nil }
        return UInt64(at)
    }

    private func allRecords(in zoneID: CKRecordZone.ID, database: CKDatabase) async throws -> [CKRecord] {
        var out: [CKRecord] = []
        var token: CKServerChangeToken?
        var more = true
        while more {
            let changes = try await database.recordZoneChanges(inZoneWith: zoneID, since: token)
            for case (_, .success(let modification)) in changes.modificationResultsByID {
                out.append(modification.record)
            }
            token = changes.changeToken
            more = changes.moreComing
        }
        return out
    }

    // 대기 시간이 지난 요청: 개인 금고 존 공유에 연락인을 읽기 전용으로 넣고, 금고 키 봉투와 이름을 그 존에 둔 뒤
    // 공유 링크를 비상 존에 남긴다. 봉투가 공유보다 먼저 저장되어야 연락인이 빈 금고를 보지 않는다.
    func release(_ contact: Contact) async throws {
        guard let participantID = try await participantID(in: contact.id) else { throw EmergencyError.noParticipant }
        let zoneID = CKRecordZone.ID(zoneName: CloudKitSchema.zoneName(vault: try personal.vaultName()))
        let granted = try personal.core.grantSharedKey(member: contact.keys)
        let me = try personal.core.identity()
        let shareKey = CKRecord(
            recordType: CloudKitSchema.RecordType.shareKey.rawValue,
            recordID: CKRecord.ID(recordName: granted.record, zoneID: zoneID)
        )
        shareKey["layout"] = Int64(1)
        shareKey["sealed"] = granted.sealed
        shareKey["fromExchangeKey"] = me.keys.exchange
        shareKey["fromSigningKey"] = me.keys.signing
        let info = CKRecord(
            recordType: CloudKitSchema.RecordType.vaultInfo.rawValue,
            recordID: CKRecord.ID(recordName: vaultInfoRecord(), zoneID: zoneID)
        )
        info["layout"] = Int64(1)
        info["sealed"] = try personal.core.sealVaultInfo(name: "비상 금고")
        _ = try await container.privateCloudDatabase.modifyRecords(saving: [shareKey, info], deleting: [], savePolicy: .allKeys)

        let share = try await personalShare()
        if !share.participants.contains(where: { $0.userIdentity.userRecordID == participantID }) {
            let participant = try await container.shareParticipant(forUserRecordID: participantID)
            participant.permission = .readOnly
            share.addParticipant(participant)
        }
        let (saved, _) = try await container.privateCloudDatabase.modifyRecords(saving: [share], deleting: [])
        guard case .success(let record)? = saved[share.recordID], let url = (record as? CKShare)?.url else {
            throw EmergencyError.noParticipant
        }
        let release = CKRecord(
            recordType: Kind.release.rawValue,
            recordID: CKRecord.ID(recordName: Name.release, zoneID: CKRecordZone.ID(zoneName: contact.id))
        )
        release["releasedAt"] = Int64(Self.nowMs())
        release["shareURL"] = Data(url.absoluteString.utf8)
        _ = try await container.privateCloudDatabase.modifyRecords(saving: [release], deleting: [], savePolicy: .allKeys)
    }

    func personalShare() async throws -> CKShare {
        let zoneID = CKRecordZone.ID(zoneName: CloudKitSchema.zoneName(vault: try personal.vaultName()))
        let id = CKRecord.ID(recordName: CKRecordNameZoneWideShare, zoneID: zoneID)
        if let existing = try? await container.privateCloudDatabase.record(for: id) as? CKShare {
            return existing
        }
        let share = CKShare(recordZoneID: zoneID)
        share[CKShare.SystemFieldKey.title] = "비상 금고"
        share.publicPermission = .none
        return share
    }

    // 비상 존 공유를 받아 둔 사람. 주인 말고는 그 연락인 한 명뿐이다.
    func participantID(in zone: String) async throws -> CKRecord.ID? {
        let id = CKRecord.ID(recordName: CKRecordNameZoneWideShare, zoneID: CKRecordZone.ID(zoneName: zone))
        guard let share = try await container.privateCloudDatabase.record(for: id) as? CKShare else { return nil }
        return share.participants.first { $0.role != .owner && $0.acceptanceStatus == .accepted }?.userIdentity.userRecordID
    }
}
#endif
