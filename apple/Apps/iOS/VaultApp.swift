import CloudKit
import Items
import SwiftUI
import VaultKit
import VaultUI

@main
struct VaultApp: App {
    @State private var services = PhoneServices()

    var body: some Scene {
        WindowGroup {
            PhoneRoot(model: services.model, session: services.session)
        }
    }
}

// 맥 앱과 같은 조립. 잠금을 풀면 마지막 사본을 읽고 CloudKit 동기화를 시작한다. 데몬과 에이전트 승인은 맥에만 있다.
@MainActor
final class PhoneServices {
    static let appGroup = Bundle.main.object(forInfoDictionaryKey: "VaultAppGroup") as? String ?? ""
    let model: ItemsModel
    let session: VaultSession
    private let syncBox = PhoneSyncBox()

    init() {
        let engine = VaultEngine(device: PhoneDevice.current)
        let directory =
            FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: Self.appGroup)
            ?? URL.applicationSupportDirectory.appendingPathComponent("Vault", isDirectory: true)
        let container = CKContainer(identifier: CloudKitSchema.container)
        let box = syncBox
        model = ItemsModel(
            engine: engine,
            record: { effects in
                Task { @MainActor in await box.sync?.record(effects: effects) }
            },
            copier: { text, concealed in Clipboard.shared.copy(text, concealed: concealed) },
            breaches: BreachRanges()
        )
        session = VaultSession(
            engine: engine,
            account: "default",
            bundles: KeyBundleFile(directory: directory),
            cloud: KeyBundleCloud(container: container),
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
            }
        )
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
}
