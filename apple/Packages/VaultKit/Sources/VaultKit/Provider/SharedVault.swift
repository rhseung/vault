#if !os(watchOS)
import Foundation

public enum SharedVaultError: Error, Equatable {
    case noDeviceCopy
    case noAppGroup
}

// 자격 증명 확장이 본 앱 없이 금고를 연다. App Group의 마지막 레코드 사본을 읽고, 이 기기 사본(Secure Enclave)을
// 생체 인증으로 연다. 확장에서 바뀐 항목은 봉인해 대기열에 넣고 본 앱이 CloudKit에 보낸다.
@MainActor
public final class SharedVault {
    public let engine: VaultEngine
    private let cache: RecordCache
    private let queue: PendingQueue
    private let deviceCopy: DeviceKeyCache

    public init(directory: URL, device: String, deviceCopy: DeviceKeyCache = DeviceKeyCache(allowPasscode: true)) {
        engine = VaultEngine(device: device)
        cache = RecordCache(directory: directory.appendingPathComponent("Records", isDirectory: true))
        queue = PendingQueue(directory: directory.appending(path: "pending", directoryHint: .isDirectory))
        self.deviceCopy = deviceCopy
    }

    public convenience init(appGroup: String) throws {
        guard let directory = FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: appGroup) else {
            throw SharedVaultError.noAppGroup
        }
        self.init(directory: directory, device: SharedDevice.id(appGroup: appGroup))
    }

    public var isOpen: Bool { engine.isUnlocked }

    public func open(reason: String) throws {
        guard !engine.isUnlocked else { return }
        guard deviceCopy.exists else { throw SharedVaultError.noDeviceCopy }
        try engine.unlockWithDeviceCopy(try deviceCopy.open(reason: reason))
        for id in cache.ids() {
            guard let entry = cache.entry(id) else { continue }
            _ = try? engine.core.receiveItem(record: entry.sealed(id: id))
        }
        // 아직 본 앱이 보내지 못한 확장의 변경도 읽어 둔다.
        queue.peek { item in _ = try? engine.core.receiveItem(record: item) }
    }

    public func run(_ op: String, input: some Encodable, approved: Bool = true) throws -> OpResult {
        let result = try engine.run(op, input: input, approved: approved)
        for id in Self.changedItems(result.effects) {
            let sealed = try engine.core.sealItem(id: id, previousKey: cache.entry(id)?.key)
            try queue.enqueue(sealed)
        }
        return result
    }

    static func changedItems(_ effects: [Data]) -> [String] {
        effects.compactMap { data in
            guard let object = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
                object["effect"] as? String == "put-item"
            else { return nil }
            return object["id"] as? String
        }
    }
}

// 확장과 본 앱이 같은 기기 아이디를 쓰도록 App Group 설정에 둔다. 기기 아이디는 HLC와 기기 목록에 들어간다.
public enum SharedDevice {
    public static func id(appGroup: String) -> String {
        let key = "deviceID"
        let shared = UserDefaults(suiteName: appGroup)
        if let id = shared?.string(forKey: key) ?? UserDefaults.standard.string(forKey: key) {
            shared?.set(id, forKey: key)
            return id
        }
        let id = UUID().uuidString.lowercased()
        shared?.set(id, forKey: key)
        UserDefaults.standard.set(id, forKey: key)
        return id
    }
}
#endif
