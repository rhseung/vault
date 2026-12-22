#if os(macOS) || os(iOS)
import AuthenticationServices
import Foundation
import VaultCore

// CXP(FIDO 자격 증명 교환). 파일을 거치지 않고 시스템이 앱 사이에서 암호화한 채로 옮긴다.
// 패스키를 다른 관리자로 옮기는 유일한 길이라 내보내기 파일에는 패스키를 넣지 않는다.
public enum CredentialExchange {
    public static let relyingPartyIdentifier = "vault.rhseung.me"
    public static let displayName = "Vault"

    public struct Skipped: Sendable, Equatable {
        public let title: String
        public let reason: String
    }

    public struct Received: Sendable {
        public let input: String
        public let skipped: [Skipped]
    }

    public enum Duplicates: String, Sendable {
        case merge, skip, keep
    }

    // 다른 앱이 이 앱을 골라 내보내면 시스템이 이 활동으로 앱을 연다. 문서의 ASCredentialExchangeActivityType 상수가 macOS SDK에 없어 값을 직접 쓴다.
    public static let activityType = "ASCredentialExchangeActivity"

    @MainActor
    public static func receive(token: UUID) async throws -> Received {
        let data = try await ASCredentialImportManager().importCredentials(token: token)
        return try received(from: data)
    }

    public static func received(from data: ASExportedCredentialData) throws -> Received {
        let encoder = JSONEncoder()
        encoder.dateEncodingStrategy = .secondsSince1970
        guard let accounts = String(bytes: try encoder.encode(data.accounts), encoding: .utf8) else {
            throw VaultEngineError.encoding
        }
        let converted = try cxfImportInput(accountsJson: accounts)
        return Received(input: converted.inputJson, skipped: converted.skipped.map(Skipped.init))
    }

    public enum FileProblem: Error, Equatable {
        case unknown, needsPassword, wrongPassword, unreadable
    }

    // 다른 관리자가 내보낸 파일(CSV, 1PUX, Bitwarden JSON 등). 형식은 내용으로 알아낸다.
    public static func received(file name: String, data: Data, password: String? = nil) throws -> Received {
        let imported = fileImportInput(name: name, bytes: data, password: password, format: nil)
        switch imported.problem {
        case .unknown: throw FileProblem.unknown
        case .needsPassword: throw FileProblem.needsPassword
        case .wrongPassword: throw FileProblem.wrongPassword
        case .unreadable: throw FileProblem.unreadable
        case nil: return Received(input: imported.inputJson, skipped: imported.skipped.map(Skipped.init))
        }
    }

    public static func guide(format: String) -> String {
        importFormats().first { $0.id == format }?.guide ?? ""
    }

    public static func imported(_ result: OpResult) -> Int {
        let output = (try? JSONSerialization.jsonObject(with: result.output)) as? [String: Any] ?? [:]
        let created = (output["created"] as? [Any])?.count ?? 0
        let merged = (output["merged"] as? [Any])?.count ?? 0
        return created + merged + (output["unchanged"] as? Int ?? 0)
    }

    public static func preview(_ received: Received, engine: VaultEngine) throws -> OpResult {
        try engine.run("import.preview", json: received.input)
    }

    public static func apply(_ received: Received, duplicates: Duplicates = .merge, engine: VaultEngine) throws -> OpResult {
        guard var input = try JSONSerialization.jsonObject(with: Data(received.input.utf8)) as? [String: Any] else {
            throw VaultEngineError.encoding
        }
        input["duplicates"] = duplicates.rawValue
        guard let json = String(bytes: try JSONSerialization.data(withJSONObject: input), encoding: .utf8) else {
            throw VaultEngineError.encoding
        }
        return try engine.run("import.apply", json: json)
    }

    public static func exportedData(
        engine: VaultEngine,
        account: String,
        userName: String,
        email: String,
        now: Date = .now
    ) throws -> (data: ASExportedCredentialData, skipped: [Skipped]) {
        let exported = try engine.core.cxfAccount(accountId: account, userName: userName, email: email)
        let decoder = JSONDecoder()
        decoder.dateDecodingStrategy = .secondsSince1970
        let importable = try decoder.decode(ASImportableAccount.self, from: Data(exported.accountJson.utf8))
        let data = ASExportedCredentialData(
            accounts: [importable],
            formatVersion: .v1,
            exporterRelyingPartyIdentifier: relyingPartyIdentifier,
            exporterDisplayName: displayName,
            timestamp: now
        )
        return (data, exported.skipped.map(Skipped.init))
    }

    // 시스템 화면이 위험을 알리고 받을 앱을 고르게 한다. 고른 뒤에야 값을 만든다.
    @MainActor
    public static func export(
        engine: VaultEngine,
        anchor: ASPresentationAnchor,
        account: String,
        userName: String,
        email: String
    ) async throws -> [Skipped] {
        let manager = ASCredentialExportManager(presentationAnchor: anchor)
        _ = try await manager.requestExport(for: nil)
        let exported = try exportedData(engine: engine, account: account, userName: userName, email: email)
        try await manager.exportCredentials(exported.data)
        return exported.skipped
    }
}
extension CredentialExchange.Skipped {
    init(_ skipped: CxfSkipped) {
        self.init(title: skipped.title, reason: skipped.reason)
    }
}
#endif
