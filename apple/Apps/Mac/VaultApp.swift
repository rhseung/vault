import Activity
import Approvals
import AutofillSetup
import CloudKit
import Developer
import Items
import Setup
import Sharing
import SwiftUI
import VaultKit
import VaultUI

@main
struct VaultApp: App {
    @NSApplicationDelegateAdaptor private var delegate: VaultAppDelegate
    @State private var services = AppServices()
    @AppStorage("showsMenuBarExtra") private var showsMenuBarExtra = true

    var body: some Scene {
        Window("Vault", id: "main") {
            VaultRoot(model: services.model, session: services.session)
        }
        .defaultSize(width: Tokens.Size.windowWidth, height: Tokens.Size.windowHeight)
        .windowStyle(.hiddenTitleBar)
        .commands {
            VaultCopyCommands()
            ExchangeCommands(model: services.model)
            ItemCommands(model: services.model, lock: services.session.lock)
            ScreenCodeCommands(model: services.model)
            LockCommands(lock: services.session.lock)
            ActivityCommands()
            UpdateCommands(updater: services.updater)
        }

        WindowGroup("항목", id: "item", for: ItemWindowKey.self) { $key in
            if let key {
                ItemWindow(model: services.model, key: key, lock: services.session.lock)
            }
        }
        .defaultSize(width: 520, height: 560)
        // 값 없이 여는 파일 > 새 윈도우(⌘N)는 빈 항목 창만 띄운다.
        .commandsRemoved()

        Window(SetupView.title, id: "setup") {
            SetupView(model: services.setup)
        }
        .windowResizability(.contentSize)

        Window("활동 기록", id: "activity") {
            ActivityView(model: services.activity)
        }
        .defaultSize(width: 560, height: 640)

        Window("개발자", id: "developer") {
            DeveloperView(model: services.developer)
        }
        .defaultSize(width: 560, height: 600)

        MenuBarExtra("Vault", systemImage: "lock.rectangle.stack", isInserted: $showsMenuBarExtra) {
            VaultMenuBarContent(model: services.model, lock: services.session.lock)
        }
        .menuBarExtraStyle(.window)

        Settings {
            TabView {
                Tab("일반", systemImage: "gearshape") {
                    VaultSettings(lock: services.session.lock)
                }
                Tab("자동완성", systemImage: "keyboard") {
                    AutofillSetupView(model: services.autofillSetup)
                }
                Tab("기기", systemImage: "laptopcomputer.and.iphone") {
                    DevicesSettings(model: services.model, rotate: services.rotateVaultKey)
                }
                Tab("사이트 규칙", systemImage: "rectangle.and.pencil.and.ellipsis") {
                    SiteRulesSettings(model: services.model)
                }
                Tab("백업", systemImage: "externaldrive") {
                    BackupSettings(schedule: services.backups, session: services.session)
                }
                Tab("공유", systemImage: "person.2") {
                    SharingView(model: services.shared)
                }
            }
        }
    }
}

// 앱을 이루는 것들을 한곳에서 만든다. 잠금을 풀면 마지막 사본을 읽고 CloudKit 동기화를 시작한다.
@MainActor
final class AppServices {
    static let appGroup = Bundle.main.object(forInfoDictionaryKey: "VaultAppGroup") as? String ?? ""
    let model: ItemsModel
    let session: VaultSession
    let updater: AppUpdater
    let approvals = ApprovalsModel()
    let activity = ActivityModel()
    let setup: SetupModel
    let autofillSetup = AutofillSetupModel { url in NSWorkspace.shared.open(url) }
    let developer = DeveloperModel { text in Clipboard.shared.copy(text, concealed: false) }
    let backups = BackupSchedule()
    let shared: SharedVaults
    private let syncBox: SyncBox
    private var daemonBridge: DaemonBridge?

    init() {
        AutofillHelperItem.register()
        let engine = VaultEngine(device: SharedDevice.id(appGroup: Self.appGroup))
        let directory =
            FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: Self.appGroup)
            ?? URL.applicationSupportDirectory.appendingPathComponent("Vault", isDirectory: true)
        let container = CKContainer(identifier: CloudKitSchema.container)
        let box = SyncBox()
        syncBox = box
        let items = Self.makeItems(engine: engine, box: box)
        model = items
        let sharedBox = SharedBox()
        let session = VaultSession(
            engine: engine,
            lock: VaultLock(store: .standard, idleTime: VaultLock.systemIdleTime),
            account: "default",
            deviceCopy: DeviceKeyCache(methods: UnlockMethods.load(appGroup: Self.appGroup)),
            bundles: KeyBundleFile(directory: directory),
            cloud: KeyBundleCloud(container: container),
            slots: RecoverySlotFile(directory: directory),
            slotCloud: RecoverySlotCloud(container: container),
            onUnlock: { engine in
                guard box.sync == nil else { return await Self.resume(box.sync, items: items, shared: sharedBox.shared) }
                let started = try? VaultSync(
                    engine: engine,
                    cache: RecordCache(directory: directory.appendingPathComponent("Records", isDirectory: true)),
                    queue: PendingQueue(appGroup: Self.appGroup),
                    container: container
                )
                box.sync = started
                items.personalFiles = started
                await started?.start()
                await started?.loadCache()
                items.sweepTrash(syncing: started)
                box.startRelay(engine: engine)
                // 이 클로저가 끝나야 잠금 화면이 걷힌다. 네트워크와 시스템을 기다리는 일은 화면을 연 뒤에 한다.
                Task {
                    await CredentialIdentities.refresh(from: engine)
                    await sharedBox.shared?.discover()
                }
            },
            onRestore: { ids in await box.sync?.upload(ids: ids) }
        )
        self.session = session
        shared = Self.makeShared(engine: engine, session: session, container: container, directory: directory, items: model)
        sharedBox.shared = shared
        VaultAppDelegate.shared = shared
        setup = Self.makeSetup(engine: engine, box: box, items: model, session: session)
        updater = AppUpdater(lock: session.lock)
        startBackground()
        Self.bindReminders(model)
    }

    private static func bindReminders(_ items: ItemsModel) {
        let reminders = ReminderScheduler()
        items.remind = { await reminders.schedule($0) }
    }

    // 잠그면 코어의 항목이 비므로 다시 풀 때마다 캐시를 넣고, 금고마다 동기화한 뒤 휴지통을 비운다.
    private static func resume(_ sync: VaultSync?, items: ItemsModel, shared: SharedVaults?) async {
        await sync?.loadCache()
        items.sweepTrash(syncing: sync)
        // 잠금 해제는 여기서 끝나야 잠금 화면이 걷힌다. 공유 금고 동기화는 기다리지 않는다.
        Task { await shared?.resume() }
    }

    func rotateVaultKey() async throws {
        guard let sync = syncBox.sync else { return }
        try await session.rotateVaultKey(with: sync)
    }

    // 창을 닫아도 에이전트 승인 요청과 예약 백업은 계속 돌아야 하므로 창이 아니라 앱 수명에 묶는다.
    private func startBackground() {
        let watcher = approvals
        Task { await watcher.watch() }
        Self.watchLock(session.lock, items: model)
        Self.scheduleBackups(backups, session: session)
        DaemonAgent.register()
        updater.start()
        let bridge = Self.makeBridge(session: session, box: syncBox, items: model)
        daemonBridge = bridge
        Task { await bridge.watch() }
    }

    // 터미널과 에이전트의 잠금 해제 요청은 앱이 Touch ID로 받아 데몬에 키를 넘긴다(developer-secrets.md 3절).
    private static func makeBridge(session: VaultSession, box: SyncBox, items: ItemsModel) -> DaemonBridge {
        DaemonBridge(
            // iCloud 계정이 바뀌면 화면은 열린 채 엔진만 잠긴다. 그때도 데몬은 옛 계정의 키를 버려야 한다.
            isOpen: { !session.lock.isLocked && session.engine.isUnlocked },
            unlock: { try await session.unlock(reason: "터미널에서 Vault 열기") },
            copyRevision: { await box.sync?.daemonRevision() ?? 0 },
            handoff: {
                let engine = session.engine
                let records = await box.sync?.daemonRecords() ?? []
                let copy = try engine.deviceCopy()
                let vault = try engine.vaultName()
                return .object([
                    "device_copy": .string(copy.base64EncodedString()),
                    "vault": .string(vault),
                    "records": .array(records),
                ])
            },
            receive: { changes in
                await box.sync?.receiveFromDaemon(changes)
                items.reload()
            }
        )
    }

    // 창을 닫아 둬도 자동 잠금 시계와 잠자기·화면 잠금 감시는 돌아야 한다.
    private static func watchLock(_ lock: VaultLock, items: ItemsModel) {
        lock.whenLocked { items.lockDown() }
        lock.observeSystem()
        Task { @MainActor in
            while !Task.isCancelled {
                try? await Task.sleep(for: .seconds(15))
                lock.tick()
            }
        }
    }

    private static func scheduleBackups(_ backups: BackupSchedule, session: VaultSession) {
        Task { @MainActor in
            while !Task.isCancelled {
                await backups.runIfDue(session: session)
                try? await Task.sleep(for: .seconds(15 * 60))
            }
        }
    }

    private static func makeItems(engine: VaultEngine, box: SyncBox) -> ItemsModel {
        ItemsModel(
            engine: engine,
            record: { effects in
                Task { @MainActor in await box.sync?.record(effects: effects) }
            },
            copier: { text, concealed in Clipboard.shared.copy(text, concealed: concealed) },
            breaches: BreachRanges()
        )
    }

    private static func makeShared(
        engine: VaultEngine,
        session: VaultSession,
        container: CKContainer,
        directory: URL,
        items: ItemsModel
    ) -> SharedVaults {
        let shared = SharedVaults(
            personal: engine,
            session: session,
            container: container,
            device: SharedDevice.id(appGroup: appGroup),
            directory: directory
        )
        shared.onChange = { vaults in
            let open = vaults.filter(\.isOpen).map { VaultChoice(id: $0.id, name: $0.name) }
            items.setVaults(open) { id in
                guard let engine = shared.engine(for: id) else { return nil }
                return VaultBinding(engine: engine, files: shared.sync(for: id)) { effects in
                    Task { await shared.sync(for: id)?.record(effects: effects) }
                }
            }
        }
        return shared
    }

    private static func makeSetup(engine: VaultEngine, box: SyncBox, items: ItemsModel, session: VaultSession) -> SetupModel {
        SetupModel(
            appGroup: appGroup,
            importer: { name, data, password in
                let received = try CredentialExchange.received(file: name, data: data, password: password)
                let result = try CredentialExchange.apply(received, engine: engine)
                Task { @MainActor in await box.sync?.record(effects: result.effects) }
                items.reload()
                return CredentialExchange.imported(result)
            },
            apply: { methods in try? session.useUnlockMethods(methods) }
        )
    }
}

private struct LockCommands: Commands {
    let lock: VaultLock

    var body: some Commands {
        CommandGroup(after: .appSettings) {
            Button("지금 잠그기") { lock.lock() }
                .keyboardShortcut("l", modifiers: [.command, .shift])
                .disabled(lock.isLocked)
        }
    }
}

private struct ActivityCommands: Commands {
    @Environment(\.openWindow) private var openWindow

    var body: some Commands {
        CommandGroup(after: .windowArrangement) {
            Button("활동 기록") { openWindow(id: "activity") }
                .keyboardShortcut("y", modifiers: [.command, .shift])
            Button("개발자") { openWindow(id: "developer") }
                .keyboardShortcut("d", modifiers: [.command, .option])
        }
        CommandGroup(after: .appSettings) {
            Button("\(SetupView.title)…") { openWindow(id: "setup") }
        }
    }
}

@MainActor
private final class SharedBox {
    var shared: SharedVaults?
}

// 초대 링크를 누르면 macOS가 공유 메타데이터를 앱에 넘긴다(Info.plist CKSharingSupported).
final class VaultAppDelegate: NSObject, NSApplicationDelegate {
    @MainActor static var shared: SharedVaults?

    func application(_ application: NSApplication, userDidAcceptCloudKitShareWith metadata: CKShare.Metadata) {
        Task { @MainActor in try? await Self.shared?.accept(metadata) }
    }

    // 앱이 꺼지면 화면 잠금과 잠자기를 볼 곳이 없으므로 데몬도 잠근다. 답이 없는 데몬 때문에 종료가 멈추지 않게 1초만 기다린다.
    func applicationWillTerminate(_ notification: Notification) {
        let done = DispatchSemaphore(value: 0)
        DispatchQueue.global(qos: .userInitiated).async {
            _ = try? DaemonClient().call("daemon.lock")
            done.signal()
        }
        _ = done.wait(timeout: .now() + 1)
    }
}

@MainActor
private final class SyncBox {
    var sync: VaultSync?
    private var relay: ApprovalRelay?

    // 맥 앞에 없을 때 아이폰·워치로 승인하도록 요청을 올린다(architecture.md 6.3).
    func startRelay(engine: VaultEngine) {
        guard relay == nil, let vault = try? engine.vaultName() else { return }
        let started = ApprovalRelay(
            daemon: DaemonClient(),
            cloud: CloudKitApprovals(vault: vault),
            seal: { try engine.sealApproval($0) }
        )
        relay = started
        Task {
            while !Task.isCancelled {
                try? await started.sync()
                try? await Task.sleep(for: .seconds(5))
            }
        }
    }
}
