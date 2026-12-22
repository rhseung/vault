import Foundation
import VaultKit

public enum ScanKind: String, CaseIterable, Identifiable, Sendable {
    case code
    case card
    case license = "drivers-license"
    case resident = "resident-card"

    public var id: String { rawValue }

    var title: String {
        switch self {
        case .code: "QR"
        case .card: "카드"
        case .license: "운전면허증"
        case .resident: "주민등록증"
        }
    }
}

// 사진에서 읽은 값을 저장 전에 보여 주고 고치게 한다.
struct ScanDraft: Equatable {
    struct Field: Identifiable, Equatable {
        let id: String
        let label: String
        let concealed: Bool
        var value: String
    }

    let type: String
    var title: String
    var fields: [Field]

    init(type: String, title: String, values: [String: String]) {
        self.type = type
        self.title = title
        let spec = VaultEngine.itemTypes.first { $0.id == type }
        fields = (spec?.fields ?? [])
            .filter { Self.scannable.contains($0.kind) }
            .map { info in
                Field(id: info.id, label: info.label.ko, concealed: Self.concealedKinds.contains(info.kind), value: values[info.id] ?? "")
            }
    }

    private static let scannable: Set<String> = ["text", "card-number", "month-year", "date", "concealed", "pin"]
    private static let concealedKinds: Set<String> = ["concealed", "pin", "password"]

    var filled: [String: String] {
        Dictionary(uniqueKeysWithValues: fields.filter { !$0.value.isEmpty }.map { ($0.id, $0.value) })
    }
}

enum ScanOutcome: Equatable {
    case saved(String)
    case unknown
}

extension ItemsModel {
    // QR 하나: 2단계 인증이면 새 로그인 항목, Wi-Fi면 새 Wi-Fi 항목을 만든다.
    func saveScannedCode(_ payload: String) -> ScanOutcome {
        var outcome = ScanOutcome.unknown
        perform {
            if payload.lowercased().hasPrefix("otpauth://") {
                let result = try engine.run("item.otp-set", input: OtpInput(uri: payload))
                record(result.effects)
                outcome = .saved(try decoder.decode(IdOutput.self, from: result.output).id)
            } else if payload.uppercased().hasPrefix("WIFI:") {
                let result = try engine.run("item.wifi-import", input: WifiInput(qr: [payload]))
                record(result.effects)
                let output = try decoder.decode(WifiOutput.self, from: result.output)
                outcome = .saved((output.created + output.updated).first ?? "")
            }
        }
        if case .saved(let id) = outcome, !id.isEmpty {
            filter = .all
            selection = id
        }
        return outcome
    }

    func readScannedText(_ lines: [String], kind: ScanKind) -> ScanDraft? {
        guard kind != .code else { return nil }
        let result = try? engine.run("item.scan-text", input: ScanTextInput(type: kind.rawValue, lines: lines))
        let values = result.flatMap { try? decoder.decode(ScanTextOutput.self, from: $0.output).fields } ?? [:]
        return ScanDraft(type: kind.rawValue, title: kind.title, values: values)
    }

    func saveScanDraft(_ draft: ScanDraft) {
        perform {
            let result = try engine.run("item.create", input: CreateScanInput(type: draft.type, title: draft.title, fields: draft.filled))
            record(result.effects)
            let id = try decoder.decode(IdOutput.self, from: result.output).id
            filter = .all
            selection = id
        }
    }

    func saveRecoveryCodes(_ lines: [String], into id: String) {
        perform {
            let input = RecoveryInput(id: id, text: lines.joined(separator: "\n"), append: false)
            record(try engine.run("item.recovery-codes-set", input: input).effects)
        }
    }
}

private struct OtpInput: Encodable {
    let uri: String
}

private struct WifiInput: Encodable {
    let qr: [String]
}

private struct WifiOutput: Decodable {
    let created: [String]
    let updated: [String]
}

private struct IdOutput: Decodable {
    let id: String
}

private struct ScanTextInput: Encodable {
    let type: String
    let lines: [String]
}

private struct ScanTextOutput: Decodable {
    let fields: [String: String]
}

private struct CreateScanInput: Encodable {
    let type: String
    let title: String
    let fields: [String: String]
}

private struct RecoveryInput: Encodable {
    let id: String
    let text: String
    let append: Bool
}
