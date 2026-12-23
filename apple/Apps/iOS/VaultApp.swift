import Approvals
import CloudKit
import Items
import Sharing
import SwiftUI
import UIKit
import UserNotifications
import VaultKit
import VaultUI
import WatchLink

@main
struct VaultApp: App {
    @UIApplicationDelegateAdaptor(PhoneAppDelegate.self) private var delegate
    @State private var services = PhoneServices()

    var body: some Scene {
        WindowGroup {
            PhoneRoot(model: services.model, session: services.session)
                .modifier(PhoneApprovals(model: services.approvals))
                .environment(\.sharingSettings, services.sharingSettings)
                .modifier(PhoneWatchSync(services: services))
                .onAppear { ShortcutInbox.shared.services = services }
        }
    }
}

// 맥과 같은 조립. 잠금을 풀면 마지막 사본을 읽고 CloudKit 동기화를 시작한다. 데몬은 맥에만 있고,
// 아이폰은 맥이 올린 에이전트 승인 요청에 답한다.
@MainActor
final class PhoneServices {
    static let appGroup = Bundle.main.object(forInfoDictionaryKey: "VaultAppGroup") as? String ?? ""
    let model: ItemsModel
    let session: VaultSession
    let approvals: RemoteApprovalsModel
    let shared: SharedVaults
    let watch = PhoneWatchLink()
    private let syncBox = PhoneSyncBox()

    var sharingSettings: SettingsDestination {
        let shared = shared
        return SettingsDestination(title: "공유 금고") { AnyView(SharingView(model: shared)) }
    }

    init() {
        let engine = VaultEngine(device: PhoneDevice.current)
        let directory =
            FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: Self.appGroup)
            ?? URL.applicationSupportDirectory.appendingPathComponent("Vault", isDirectory: true)
        let container = CKContainer(identifier: CloudKitSchema.container)
        let box = syncBox
        let items = Self.makeItems(engine: engine, box: box)
        model = items
        approvals = RemoteApprovalsModel(responder: PhoneApprovalResponder(engine: engine))
        let sharedBox = PhoneSharedBox()
        let session = VaultSession(
            engine: engine,
            lock: VaultLock(store: .standard),
            account: "default",
            bundles: KeyBundleFile(directory: directory),
            cloud: KeyBundleCloud(container: container),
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
                // 이 클로저가 끝나야 잠금 화면이 걷힌다. 알림 권한 창과 네트워크를 기다리는 일은 화면을 연 뒤에 한다.
                Task {
                    await PhoneDevice.register(engine: engine, sync: started)
                    await sharedBox.shared?.discover()
                }
            }
        )
        self.session = session
        shared = SharedVaults(
            personal: engine,
            session: session,
            container: container,
            device: PhoneDevice.current,
            directory: directory
        )
        sharedBox.shared = shared
        PhoneSceneDelegate.shared = shared
        Self.bindVaults(shared: shared, items: model)
    }

    // 잠그면 코어의 항목이 비므로 다시 풀 때마다 캐시를 넣고, 금고마다 동기화한 뒤 휴지통을 비운다.
    private static func resume(_ sync: VaultSync?, items: ItemsModel, shared: SharedVaults?) async {
        await sync?.loadCache()
        items.sweepTrash(syncing: sync)
        // 잠금 해제는 여기서 끝나야 잠금 화면이 걷힌다. 공유 금고 동기화는 기다리지 않는다.
        Task { await shared?.resume() }
    }

    private static func makeItems(engine: VaultEngine, box: PhoneSyncBox) -> ItemsModel {
        ItemsModel(
            engine: engine,
            record: { effects in
                Task { @MainActor in await box.sync?.record(effects: effects) }
            },
            copier: { text, concealed in Clipboard.shared.copy(text, concealed: concealed) },
            breaches: BreachRanges()
        )
    }

    // 열린 공유 금고를 목록 화면의 금고 고르기에 넣는다.
    private static func bindVaults(shared: SharedVaults, items: ItemsModel) {
        let reminders = ReminderScheduler()
        items.remind = { await reminders.schedule($0) }
        shared.onChange = { vaults in
            let open = vaults.filter(\.isOpen).map { VaultChoice(id: $0.id, name: $0.name) }
            items.setVaults(open) { id in
                guard let engine = shared.engine(for: id) else { return nil }
                return VaultBinding(engine: engine, files: shared.sync(for: id)) { effects in
                    Task { await shared.sync(for: id)?.record(effects: effects) }
                }
            }
        }
    }
}

@MainActor
private final class PhoneSharedBox {
    var shared: SharedVaults?
}

// 초대 링크를 누르면 iOS가 공유 메타데이터를 장면 대리자에 넘긴다(Info.plist CKSharingSupported).
final class PhoneSceneDelegate: NSObject, UIWindowSceneDelegate {
    @MainActor static var shared: SharedVaults?

    func windowScene(_ windowScene: UIWindowScene, userDidAcceptCloudKitShareWith metadata: CKShare.Metadata) {
        Task { @MainActor in try? await Self.shared?.accept(metadata) }
    }
}

@MainActor
private final class PhoneSyncBox {
    var sync: VaultSync?
}

enum PhoneDevice {
    static var current: String {
        let key = "deviceID"
        if let id = UserDefaults.standard.string(forKey: key) { return id }
        let id = UUID().uuidString.lowercased()
        UserDefaults.standard.set(id, forKey: key)
        return id
    }

    // 승인에 쓸 서명 공개키를 기기 목록에 올리고, 잠겨 있을 때 푸시를 받아 볼 금고 이름을 적어 둔다.
    @MainActor
    static func register(engine: VaultEngine, sync: VaultSync?) async {
        guard let key = try? DeviceSigningKeyStore().publicKey() else { return }
        let input = RegisterInput(
            name: UIDevice.current.name,
            kind: UIDevice.current.userInterfaceIdiom == .pad ? "ipad" : "iphone",
            signingKey: key.base64EncodedString()
        )
        if let result = try? engine.run("device.register", input: input) {
            await sync?.record(effects: result.effects)
        }
        if let vault = try? engine.vaultName() {
            UserDefaults.standard.set(vault, forKey: ApprovalNotifier.vaultKey)
        }
        _ = try? await UNUserNotificationCenter.current().requestAuthorization(options: [.alert, .sound])
    }
}

private struct RegisterInput: Encodable {
    let name: String
    let kind: String
    let signingKey: String

    enum CodingKeys: String, CodingKey {
        case name, kind
        case signingKey = "signing_key"
    }
}

// 잠겨 있으면 요청을 열 수 없으므로 빈 목록을 돌려준다. 금고를 연 뒤 승인 시트가 뜬다.
@MainActor
final class PhoneApprovalResponder: ApprovalAnswering {
    private let engine: VaultEngine
    private var responder: ApprovalResponder?

    init(engine: VaultEngine) {
        self.engine = engine
    }

    private func ready() -> ApprovalResponder? {
        guard engine.isUnlocked, let vault = try? engine.vaultName() else { return nil }
        if let responder { return responder }
        let engine = engine
        let made = ApprovalResponder(
            cloud: CloudKitApprovals(vault: vault),
            open: { id, sealed in try engine.openApproval(id: id, sealed: sealed) },
            device: PhoneDevice.current,
            signingKey: { try DeviceSigningKeyStore().secret() }
        )
        responder = made
        return made
    }

    func requests() async throws -> [RemoteApprovalRequest] {
        try await ready()?.requests() ?? []
    }

    func answer(_ id: String, approve: Bool, scope: String, duration: String) async throws {
        try await ready()?.answer(id, approve: approve, scope: scope, duration: duration)
    }
}

struct PhoneApprovals: ViewModifier {
    let model: RemoteApprovalsModel
    @Environment(\.scenePhase) private var phase

    func body(content: Content) -> some View {
        content
            .sheet(isPresented: Binding(get: { !model.requests.isEmpty }, set: { _ in })) {
                ScrollView {
                    RemoteApprovalList(model: model)
                        .padding(Tokens.Space.sectionGap)
                }
                .background(.token(Tokens.Colors.background))
                .presentationDetents([.medium, .large])
                .interactiveDismissDisabled()
            }
            .task(id: phase) {
                guard phase == .active else { return }
                while !Task.isCancelled {
                    await model.refresh()
                    try? await Task.sleep(for: .seconds(5))
                }
            }
    }
}

// 맥이 요청을 올리면 CloudKit 푸시로 깨어나 알림을 띄운다. 요청 내용은 금고 키로 봉인돼 있어 알림에는 개수만 쓴다.
enum ApprovalNotifier {
    static let vaultKey = "approvalVault"
    private static let seenKey = "approvalNotified"

    static func check() async {
        guard let vault = UserDefaults.standard.string(forKey: vaultKey),
            let stored = try? await CloudKitApprovals(vault: vault).stored()
        else { return }
        let waiting = stored.filter { $0.answer == nil }.map(\.id)
        let seen = Set(UserDefaults.standard.stringArray(forKey: seenKey) ?? [])
        UserDefaults.standard.set(waiting, forKey: seenKey)
        guard !waiting.allSatisfy(seen.contains) else { return }
        let content = UNMutableNotificationContent()
        content.title = waiting.count == 1 ? "에이전트 승인 요청" : "에이전트 승인 요청 \(waiting.count)개"
        content.sound = .default
        content.threadIdentifier = "approvals"
        let request = UNNotificationRequest(identifier: "approvals", content: content, trigger: nil)
        try? await UNUserNotificationCenter.current().add(request)
    }
}

final class PhoneAppDelegate: NSObject, UIApplicationDelegate {
    func application(
        _ application: UIApplication,
        didFinishLaunchingWithOptions launchOptions: [UIApplication.LaunchOptionsKey: Any]?
    ) -> Bool {
        application.registerForRemoteNotifications()
        return true
    }

    func application(
        _ application: UIApplication,
        didReceiveRemoteNotification userInfo: [AnyHashable: Any]
    ) async -> UIBackgroundFetchResult {
        await ApprovalNotifier.check()
        return .newData
    }

    func application(
        _ application: UIApplication,
        configurationForConnecting connectingSceneSession: UISceneSession,
        options: UIScene.ConnectionOptions
    ) -> UISceneConfiguration {
        let configuration = UISceneConfiguration(name: nil, sessionRole: connectingSceneSession.role)
        configuration.delegateClass = PhoneSceneDelegate.self
        return configuration
    }
}
