import Foundation
import Security
import VaultCore

public typealias ItemTypeInfo = VaultCore.ItemTypeInfo
public typealias FieldInfo = VaultCore.FieldInfo
public typealias SectionInfo = VaultCore.SectionInfo
public typealias OpInfo = VaultCore.OpInfo
public typealias CoreError = VaultCore.CoreError

public enum Caller: Sendable, Equatable {
    case human
    case agent(String)

    var info: CallerInfo {
        switch self {
        case .human: .human
        case .agent(let name): .agent(name: name)
        }
    }
}

public struct OpResult: Sendable {
    public let effects: [Data]
    public let output: Data
}

public enum VaultEngineError: Error, Equatable {
    case entropy
    case encoding
}

// Core는 UniFFI가 안에서 Mutex로 지키고 나머지는 바꾸지 않는 값이라, 잠금 해제 뒤 동기화 actor에 넘겨도 된다.
public final class VaultEngine: @unchecked Sendable {
    public static var version: String { coreVersion() }
    public static var itemTypes: [ItemTypeInfo] { VaultCore.itemTypes() }
    public static func fillKindName(_ kind: String) -> String { VaultCore.fillKindName(kind: kind) }
    public static var ops: [OpInfo] { VaultCore.ops() }

    let core: Core
    private let device: String
    private let encoder = JSONEncoder()

    public init(device: String) {
        self.device = device
        core = Core()
    }

    // 공유 금고 하나에 엔진 하나. 키 묶음은 개인 금고 엔진과 함께 써서 같이 잠기고 같이 열린다.
    public init(device: String, vault: String, sharingKeysWith personal: VaultEngine) {
        self.device = device
        core = Core.forVault(vault: vault, keysFrom: personal.core)
    }

    public func run(
        _ op: String,
        input: some Encodable,
        caller: Caller = .human,
        approved: Bool = false,
        now: Date = .now
    ) throws -> OpResult {
        guard let json = String(bytes: try encoder.encode(input), encoding: .utf8) else {
            throw VaultEngineError.encoding
        }
        return try run(op, json: json, caller: caller, approved: approved, now: now)
    }

    // 코어가 이미 JSON으로 만들어 준 입력(가져오기 초안 등)을 다시 인코딩하지 않고 넘긴다.
    public func run(
        _ op: String,
        json: String,
        caller: Caller = .human,
        approved: Bool = false,
        now: Date = .now
    ) throws -> OpResult {
        let env = EnvInfo(
            nowMs: UInt64(max(0, now.timeIntervalSince1970 * 1000)),
            device: device,
            seed: try Self.seed(),
            caller: caller.info,
            approved: approved
        )
        let outcome = try core.run(op: op, inputJson: json, env: env)
        return OpResult(
            effects: outcome.effectsJson.map { Data($0.utf8) },
            output: Data(outcome.outputJson.utf8)
        )
    }

    public var isUnlocked: Bool { core.isUnlocked() }

    public func createAccount(rootKey: Data, account: String) throws -> Data {
        try core.createAccount(rootKey: rootKey, account: account)
    }

    public func unlock(rootKey: Data, account: String, bundle: Data) throws {
        try core.unlock(rootKey: rootKey, account: account, bundle: bundle)
    }

    public func deviceCopy() throws -> Data {
        try core.deviceCopy()
    }

    public func unlockWithDeviceCopy(_ copy: Data) throws {
        try core.unlockWithDeviceCopy(copy: copy)
    }

    public func vaultName() throws -> String {
        try core.vaultName()
    }

    // 맥의 승인 요청(daemon.remote-records의 레코드 하나)을 금고 키로 봉인한다.
    public func sealApproval(_ recordJSON: String) throws -> Data {
        try core.sealApproval(recordJson: recordJSON)
    }

    public func openApproval(id: String, sealed: Data) throws -> String {
        try core.openApproval(id: id, sealed: sealed)
    }

    public func lock() throws {
        try core.lock()
    }

    // 코어는 난수를 만들지 않으므로 아이디용 씨앗을 여기서 넘긴다.
    private static func seed() throws -> Data {
        var bytes = [UInt8](repeating: 0, count: 16)
        guard SecRandomCopyBytes(kSecRandomDefault, bytes.count, &bytes) == errSecSuccess else {
            throw VaultEngineError.entropy
        }
        return Data(bytes)
    }
}
