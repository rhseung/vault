#if !os(watchOS)
import CloudKit
import Foundation
import Observation
import OSLog
import Security
import VaultCore

private let log = Logger(subsystem: "me.rhseung.vault", category: "session")

public enum VaultSessionError: Error, Equatable {
    case noAccount
    case noRootKey
    case noKeyBundle
    case noRecoverySlot
    case locked
    case cancelled
}

// 금고를 여는 순서(architecture.md 3.4).
// 1. 이 기기의 Secure Enclave 사본이 있으면 생체 인증으로 열고 끝낸다. 동기화 키체인은 건드리지 않는다.
// 2. 없으면 iCloud 키체인의 루트 키로 KeyBundle을 열고, 그 자리에서 사본을 만든다.
// 3. 루트 키도 KeyBundle도 없으면 noAccount를 던진다. 새 기기에서 키체인 동기화가 늦게 와도 계정을 새로 만들지 않도록
//    계정 만들기는 사람이 누를 때만 한다.
@MainActor
@Observable
public final class VaultSession {
    public let engine: VaultEngine
    public let lock: VaultLock
    public private(set) var needsRecovery = false
    public private(set) var needsAccount = false

    private let account: String
    private let rootKeys: RootKeyStore
    private var deviceCopy: DeviceKeyCache
    private let bundles: KeyBundleFile
    private let cloud: KeyBundleCloud?
    private let slots: RecoverySlotFile?
    private let slotCloud: RecoverySlotCloud?
    private let onUnlock: @MainActor (VaultEngine) async -> Void
    private let onRestore: @MainActor ([String]) async -> Void
    @ObservationIgnored private let unlocking = SingleFlight()

    public init(
        engine: VaultEngine,
        lock: VaultLock = VaultLock(),
        account: String,
        rootKeys: RootKeyStore = RootKeyStore(),
        deviceCopy: DeviceKeyCache = DeviceKeyCache(allowPasscode: true),
        bundles: KeyBundleFile,
        cloud: KeyBundleCloud? = nil,
        slots: RecoverySlotFile? = nil,
        slotCloud: RecoverySlotCloud? = nil,
        onUnlock: @escaping @MainActor (VaultEngine) async -> Void = { _ in },
        onRestore: @escaping @MainActor ([String]) async -> Void = { _ in }
    ) {
        self.engine = engine
        self.lock = lock
        self.account = account
        self.rootKeys = rootKeys
        self.deviceCopy = deviceCopy
        self.bundles = bundles
        self.cloud = cloud
        self.slots = slots
        self.slotCloud = slotCloud
        self.onUnlock = onUnlock
        self.onRestore = onRestore
        lock.whenLocked { try? engine.lock() }
    }

    // 이 기기에 KeyBundle이 없으면 처음부터 금고 만들기를 보여 준다. 그전에는 물어볼 기기 사본이 없어 생체 인증이 뜨지 않는다.
    // 루트 키만 있는 것은 금고 만들기가 중간에 멈춘 흔적이거나 새 기기라 아직 KeyBundle을 받지 않은 경우다. 둘 다 금고 만들기에서 처리한다.
    public func prepare() {
        guard !deviceCopy.exists else {
            log.info("prepare device copy present")
            return
        }
        let root = try? rootKeys.load()
        let bundle = try? bundles.load()
        needsAccount = bundle == nil
        log.info("prepare root=\(root != nil, privacy: .public) bundle=\(bundle != nil, privacy: .public)")
    }

    // 생체 인증 창이 떠 있는 동안 누른 버튼은 창이 닫힌 뒤에야 온다. 이미 열렸거나 여는 중이면 다시 묻지 않는다.
    public func unlock(reason: String) async throws {
        guard lock.isLocked || !engine.isUnlocked else { return }
        try await unlocking.run { try await self.open(reason: reason) }
    }

    private func open(reason: String) async throws {
        if deviceCopy.exists {
            // 사본이 있는데 생체 인증이 실패하면 여기서 멈춘다. 루트 키로 넘어가면 생체 인증을 건너뛰게 된다.
            let copy: Data
            do {
                copy = try deviceCopy.open(reason: reason)
            } catch KeychainError.cancelled, KeychainError.status(errSecUserCanceled) {
                throw VaultSessionError.cancelled
            } catch {
                log.error("device copy open failed: \(String(describing: error), privacy: .public)")
                throw error
            }
            try engine.unlockWithDeviceCopy(copy)
        } else {
            try await openWithRootKey()
        }
        needsRecovery = false
        needsAccount = false
        await onUnlock(engine)
        lock.unlocked()
        Task {
            await publishMissingBundle()
            await publishMissingSlot()
        }
    }

    // CloudKit 환경이 바뀌면 그쪽에는 KeyBundle이 없다. 올려 두지 않으면 다른 기기가 이 금고를 찾지 못하고 새로 만든다.
    private func publishMissingBundle() async {
        guard let cloud else { return }
        do {
            guard let bundle = try bundles.load(), try await cloud.fetch() == nil else { return }
            try await cloud.save(bundle)
            log.info("published key bundle to an empty CloudKit environment")
        } catch {
            log.error("key bundle publish failed: \(String(describing: error), privacy: .public)")
        }
    }

    // 복구 슬롯도 옮기지 않으면 이 맥을 잃었을 때 이미 뽑아 둔 복구 키트로 새 기기를 열 수 없다.
    private func publishMissingSlot() async {
        guard let slotCloud else { return }
        do {
            guard let slot = try slots?.load(), try await slotCloud.fetch() == nil else { return }
            try await slotCloud.save(slot)
            log.info("published recovery slot to an empty CloudKit environment")
        } catch {
            log.error("recovery slot publish failed: \(String(describing: error), privacy: .public)")
        }
    }

    // 이미 KeyBundle이 있으면(다른 기기에서 만든 금고) 새로 만들지 않고 그것으로 연다.
    // KeyBundle이 어디에도 없는데 루트 키만 있으면 만들다 멈춘 흔적이라 지우고 새 키로 만든다. 그 키로 잠근 것은 아무것도 없다.
    public func createAccount() async throws {
        var existing = try bundles.load() != nil
        if !existing { existing = try await cloud?.fetch() != nil }
        if existing {
            try await unlock(reason: "금고 열기")
            return
        }
        if try rootKeys.load() != nil {
            log.info("discarding root key left by an unfinished vault creation")
            try rootKeys.delete()
        }
        let root = try Self.newRootKey()
        try rootKeys.save(root)
        let sealed = try engine.createAccount(rootKey: root, account: account)
        try bundles.save(sealed)
        try await cloud?.save(sealed)
        try deviceCopy.store(try engine.deviceCopy())
        needsAccount = false
        await onUnlock(engine)
        lock.unlocked()
    }

    // 금고 키를 바꾸면 새 KeyBundle을 CloudKit과 이 기기에 저장하고 사본도 새로 만든다.
    public func saveRotatedBundle(_ sealed: Data) async throws {
        try await cloud?.save(sealed)
        try bundles.save(sealed)
        try deviceCopy.store(try engine.deviceCopy())
    }

    // 공유 금고 키를 더하거나 빼면 KeyBundle을 루트 키로 다시 봉인해 저장한다.
    func resealBundle(_ change: (Data, String) throws -> Data) async throws {
        guard let root = try rootKeys.load() else { throw VaultSessionError.noRootKey }
        try await saveRotatedBundle(try change(root, account))
    }

    // 기기를 목록에서 빼도 그 기기는 받은 금고 키를 갖고 있다. 새 키로 바꿔야 앞으로의 변경을 못 연다.
    public func rotateVaultKey(with sync: VaultSync) async throws {
        let (root, account) = try rootKeyAndAccount()
        try await sync.rotateVaultKey(rootKey: root, account: account) { sealed in
            try await self.saveRotatedBundle(sealed)
        }
    }

    func rootKeyAndAccount() throws -> (Data, String) {
        guard let root = try rootKeys.load() else { throw VaultSessionError.noRootKey }
        return (root, account)
    }

    // 여는 방법을 바꾸면 사본을 새 조건으로 다시 감싼다. 잠겨 있으면 다음에 열 때 만든다.
    public func useUnlockMethods(_ methods: UnlockMethods) throws {
        deviceCopy = DeviceKeyCache(methods: methods)
        guard engine.isUnlocked else {
            try deviceCopy.reset()
            return
        }
        try deviceCopy.store(try engine.deviceCopy())
    }

    public func lockNow() {
        try? engine.lock()
        lock.lock()
    }

    // 다른 기기에서 키를 바꾸거나 복구 키로 루트 키를 되찾으면 사본을 다시 만든다.
    public func forgetDeviceCopy() throws {
        try deviceCopy.reset()
    }

    public var hasRecoveryKit: Bool {
        (try? slots?.load()) != nil
    }

    // 새 키트의 슬롯을 저장하는 순간 이전 키트는 쓸 수 없다. 열려 있을 때만 만든다.
    public func makeRecoveryKit(now: Date = .now) async throws -> RecoveryKitPage {
        guard engine.isUnlocked else { throw VaultSessionError.locked }
        guard let root = try rootKeys.load() else { throw VaultSessionError.noRootKey }
        let kit = try Recovery.makeKit(rootKey: root, account: account)
        try await slotCloud?.save(kit.slot)
        try slots?.save(kit.slot)
        return RecoveryKitPage(kit: kit, account: account, createdAt: now)
    }

    // 루트 키가 iCloud 키체인에서 사라졌을 때. CloudKit의 슬롯을 복구 키로 열어 루트 키를 되돌린다.
    public func recover(key: String) async throws {
        var slot = try slots?.load()
        if slot == nil { slot = try await slotCloud?.fetch() }
        guard let slot else { throw VaultSessionError.noRecoverySlot }
        try Recovery.restore(key: key, account: account, slot: slot, store: rootKeys)
        try slots?.save(slot)
        try deviceCopy.reset()
        try await unlock(reason: "금고 열기")
    }

    // 백업이 루트 키 봉인을 담고 있어 루트 키를 다시 쓰지 않는다. 키체인에 없으면 복구 키로 백업의 슬롯을 연다.
    public func restore(backup bytes: Data, recoveryKey: String?) async throws {
        let root: Data
        if let recoveryKey {
            root = try backupRootFromRecovery(bytes: bytes, recoveryKey: recoveryKey)
        } else if let saved = try rootKeys.load() {
            root = saved
        } else {
            throw VaultSessionError.noRootKey
        }
        let restored = try engine.core.restoreBackup(bytes: bytes, rootKey: root)
        try rootKeys.save(root)
        try bundles.save(restored.sealedBundle)
        try await cloud?.save(restored.sealedBundle)
        try deviceCopy.store(try engine.deviceCopy())
        needsRecovery = false
        needsAccount = false
        await onUnlock(engine)
        await onRestore(restored.ids)
        lock.unlocked()
    }

    #if os(macOS)
    // 정기 백업은 금고가 열려 있을 때만 쓴다. 루트 키는 KeyBundle을 다시 봉인하는 데만 쓰고 파일에는 암호문만 들어간다.
    @discardableResult
    public func writeBackup(with writer: BackupWriter, now: Date = .now) async throws -> URL {
        guard engine.isUnlocked else { throw VaultSessionError.locked }
        guard let root = try rootKeys.load() else { throw VaultSessionError.noRootKey }
        var slot = try slots?.load()
        if slot == nil { slot = try? await slotCloud?.fetch() }
        return try writer.write(engine: engine, rootKey: root, account: account, recoverySlot: slot, now: now)
    }
    #endif

    private func openWithRootKey() async throws {
        let root = try rootKeys.load()
        var bundle = try bundles.load()
        if bundle == nil, let fetched = try await cloud?.fetch() {
            try bundles.save(fetched)
            bundle = fetched
        }
        switch (root, bundle) {
        case (let root?, let bundle?):
            try engine.unlock(rootKey: root, account: account, bundle: bundle)
        case (nil, nil):
            needsAccount = true
            throw VaultSessionError.noAccount
        case (nil, _?):
            needsRecovery = true
            throw VaultSessionError.noRootKey
        case (_?, nil):
            needsAccount = true
            throw VaultSessionError.noKeyBundle
        }
        try deviceCopy.store(try engine.deviceCopy())
    }

    private static func newRootKey() throws -> Data {
        var bytes = [UInt8](repeating: 0, count: 32)
        guard SecRandomCopyBytes(kSecRandomDefault, bytes.count, &bytes) == errSecSuccess else {
            throw VaultEngineError.entropy
        }
        return Data(bytes)
    }
}

// 봉인된 KeyBundle의 이 기기 사본. CloudKit의 KeyBundle 레코드를 받으면 여기에 덮어쓴다.
public struct KeyBundleFile: Sendable {
    private let url: URL

    public init(directory: URL) {
        url = directory.appendingPathComponent("KeyBundle.sealed")
    }

    public init?(appGroup: String) {
        guard let container = FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: appGroup) else { return nil }
        self.init(directory: container)
    }

    public func load() throws -> Data? {
        guard FileManager.default.fileExists(atPath: url.path) else { return nil }
        return try Data(contentsOf: url)
    }

    public func save(_ sealed: Data) throws {
        try FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
        try sealed.write(to: url, options: [.atomic, .completeFileProtectionUntilFirstUserAuthentication])
    }
}
// KeyBundle 레코드는 계정에 하나다. 기본 존에 고정 이름으로 둔다.
public actor KeyBundleCloud {
    private static var recordID: CKRecord.ID { CKRecord.ID(recordName: "keybundle") }
    private let database: CKDatabase

    public init(container: CKContainer) {
        database = container.privateCloudDatabase
    }

    public func fetch() async throws -> Data? {
        do {
            let record = try await database.record(for: Self.recordID)
            return record["sealed"] as? Data
        } catch let error as CKError where error.code == .unknownItem {
            return nil
        }
    }

    public func save(_ sealed: Data) async throws {
        let existing = try? await database.record(for: Self.recordID)
        let record = existing ?? CKRecord(recordType: CloudKitSchema.RecordType.keyBundle.rawValue, recordID: Self.recordID)
        record["layout"] = 2 as NSNumber
        record["sealed"] = sealed as NSData
        _ = try await database.modifyRecords(saving: [record], deleting: [], savePolicy: .allKeys)
    }
}
#endif
