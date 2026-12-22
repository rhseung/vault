import Activity
import Approvals
import AutofillSetup
import CloudKit
import Developer
import Items
import Setup
import SwiftUI
import VaultKit
import VaultUI

@main
struct VaultApp: App {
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
            ActivityCommands()
        }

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
                Tab("백업", systemImage: "externaldrive") {
                    BackupSettings(schedule: services.backups, session: services.session)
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
    let approvals = ApprovalsModel()
    let activity = ActivityModel()
    let setup: SetupModel
    let autofillSetup = AutofillSetupModel { url in NSWorkspace.shared.open(url) }
    let developer = DeveloperModel { text in Clipboard.shared.copy(text, concealed: false) }
    let backups = BackupSchedule()
    private let syncBox: SyncBox

    init() {
        AutofillHelperItem.register()
        let engine = VaultEngine(device: SharedDevice.id(appGroup: Self.appGroup))
        let directory =
            FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: Self.appGroup)
            ?? URL.applicationSupportDirectory.appendingPathComponent("Vault", isDirectory: true)
        let container = CKContainer(identifier: CloudKitSchema.container)
        let box = SyncBox()
        syncBox = box
        model = ItemsModel(
            engine: engine,
            record: { effects in
                Task { @MainActor in await box.sync?.record(effects: effects) }
            },
            copier: { text, concealed in Clipboard.shared.copy(text, concealed: concealed) },
            breaches: BreachRanges()
        )
        let session = VaultSession(
            engine: engine,
            account: "default",
            deviceCopy: DeviceKeyCache(methods: UnlockMethods.load(appGroup: Self.appGroup)),
            bundles: KeyBundleFile(directory: directory),
            cloud: KeyBundleCloud(container: container),
            slots: RecoverySlotFile(directory: directory),
            slotCloud: RecoverySlotCloud(container: container),
            onUnlock: { engine in
                guard box.sync == nil else { return }
                let started = try? VaultSync(
                    engine: engine,
                    cache: RecordCache(directory: directory.appendingPathComponent("Records", isDirectory: true)),
                    queue: PendingQueue(appGroup: Self.appGroup),
                    container: container
                )
                box.sync = started
                await started?.start()
                await started?.loadCache()
                await CredentialIdentities.refresh(from: engine)
                box.startRelay(engine: engine)
            },
            onRestore: { ids in
                await box.sync?.upload(ids: ids)
            }
        )
        self.session = session
        setup = Self.makeSetup(engine: engine, box: box, items: model, session: session)
        // 창을 닫아도 에이전트 승인 요청은 계속 받아야 하므로 창이 아니라 앱 수명에 묶는다.
        let watcher = self.approvals
        Task { await watcher.watch() }
        Self.scheduleBackups(backups, session: session)
        DaemonAgent.register()
    }

    private static func scheduleBackups(_ backups: BackupSchedule, session: VaultSession) {
        Task { @MainActor in
            while !Task.isCancelled {
                await backups.runIfDue(session: session)
                try? await Task.sleep(for: .seconds(15 * 60))
            }
        }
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
