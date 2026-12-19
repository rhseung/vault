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
    private let signals: URL

    public init(directory: URL, device: String, deviceCopy: DeviceKeyCache = DeviceKeyCache(allowPasscode: true)) {
        engine = VaultEngine(device: device)
        signals = directory.appending(path: "signals", directoryHint: .isDirectory)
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
        applySignals()
    }

    // 사이트의 Signal API 알림은 사용자 상호작용 없이 오므로 금고가 잠겨 있으면 적어 두었다가 다음에 열 때 반영한다.
    public func report(_ signal: PasskeySignal) {
        guard engine.isUnlocked else {
            try? FileManager.default.createDirectory(at: signals, withIntermediateDirectories: true)
            let file = signals.appending(path: "\(UUID().uuidString).json")
            try? JSONEncoder().encode(signal).write(to: file, options: .atomic)
            return
        }
        _ = try? run("autofill.passkey-signal", input: signal)
    }

    private func applySignals() {
        let files = (try? FileManager.default.contentsOfDirectory(at: signals, includingPropertiesForKeys: nil)) ?? []
        for file in files.sorted(by: { $0.lastPathComponent < $1.lastPathComponent }) {
            if let data = try? Data(contentsOf: file), let signal = try? JSONDecoder().decode(PasskeySignal.self, from: data) {
                _ = try? run("autofill.passkey-signal", input: signal)
            }
            try? FileManager.default.removeItem(at: file)
        }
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

public struct PasskeySignal: Codable, Equatable, Sendable {
    public var rpId: String
    public var signal: String
    public var credentialId: String?
    public var userHandle: String?
    public var credentialIds: [String]?
    public var name: String?
    public var displayName: String?

    public static func unknown(rpId: String, credential: Data) -> Self {
        Self(rpId: rpId, signal: "unknown", credentialId: credential.base64URL)
    }

    public static func accepted(rpId: String, userHandle: Data, credentials: [Data]) -> Self {
        Self(rpId: rpId, signal: "accepted", userHandle: userHandle.base64URL, credentialIds: credentials.map(\.base64URL))
    }

    public static func rename(rpId: String, userHandle: Data, name: String) -> Self {
        Self(rpId: rpId, signal: "rename", userHandle: userHandle.base64URL, name: name)
    }

    enum CodingKeys: String, CodingKey {
        case rpId = "rp_id"
        case signal
        case credentialId = "credential_id"
        case userHandle = "user_handle"
        case credentialIds = "credential_ids"
        case name
        case displayName = "display_name"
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
