import Foundation
import VaultKit

public struct ApprovalRequest: Identifiable, Equatable, Sendable {
    public enum Kind: String, Sendable {
        case op, grant, access, secret, fill
    }

    public let id: String
    public let kind: Kind
    public let agent: String?
    public let atMs: UInt64
    public let summary: JSONValue

    public init?(_ value: JSONValue) {
        guard let id = value["id"]?.string, let kind = value["kind"]?.string.flatMap(Kind.init(rawValue:)) else { return nil }
        self.id = id
        self.kind = kind
        agent = value["agent"]?.string
        atMs = UInt64(max(0, value["at_ms"]?.number ?? 0))
        summary = value
    }

    var secrets: [String] { summary["secrets"]?.strings ?? [] }

    public var title: String {
        switch kind {
        case .access, .grant:
            let names = secrets.joined(separator: ", ")
            return "\(names)\(Korean.objectParticle(after: names)) 쓰려고 합니다"
        case .secret:
            let name = summary["name"]?.string ?? ""
            return "\(name)\(Korean.objectParticle(after: name)) 넣어 주세요"
        case .op:
            return Self.opTitle(summary["op"]?.string ?? "")
        case .fill:
            let title = summary["title"]?.string ?? ""
            return "\(title)\(Korean.objectParticle(after: title)) 채우려고 합니다"
        }
    }

    var rows: [ApprovalRow] {
        var rows: [ApprovalRow] = []
        if let project = summary["project"]?.string, !project.isEmpty {
            rows.append(ApprovalRow(label: "프로젝트", value: URL(fileURLWithPath: project).lastPathComponent))
        }
        switch kind {
        case .access, .grant:
            let modes = summary["mode"]?.string.map { [$0] } ?? summary["modes"]?.strings ?? []
            if !modes.isEmpty {
                rows.append(ApprovalRow(label: "방식", value: modes.map(Self.modeTitle).joined(separator: ", ")))
            }
            if let command = summary["command"]?.string { rows.append(ApprovalRow(label: "명령", value: command)) }
        case .secret:
            if let description = summary["description"]?.string, !description.isEmpty {
                rows.append(ApprovalRow(label: "용도", value: description))
            }
        case .op, .fill:
            if let site = summary["site"]?.string {
                rows.append(ApprovalRow(label: "사이트", value: site))
            }
            if let title = summary["title"]?.string ?? summary["ref"]?.string ?? summary["item"]?.string ?? summary["id"]?.string {
                rows.append(ApprovalRow(label: "항목", value: title))
            }
            let fields = summary["fields"]?.strings ?? []
            if !fields.isEmpty { rows.append(ApprovalRow(label: "칸", value: fields.joined(separator: ", "))) }
        }
        return rows
    }

    static func opTitle(_ op: String) -> String {
        let titles = [
            "item.create": "항목을 만들려고 합니다",
            "item.edit": "항목을 고치려고 합니다",
            "item.edit-field": "칸을 고치려고 합니다",
            "item.add-field": "칸을 더하려고 합니다",
            "item.remove-field": "칸을 지우려고 합니다",
            "item.trash": "항목을 휴지통으로 옮기려고 합니다",
            "item.purge": "항목을 영구 삭제하려고 합니다",
            "item.empty-trash": "휴지통을 비우려고 합니다",
            "ref.write": "값을 바꾸려고 합니다",
            "item.env-set": "환경 변수를 바꾸려고 합니다",
            "import.apply": "가져오기를 하려고 합니다",
            "autofill.agent-login": "브라우저에서 로그인하려고 합니다",
            "item.reveal": "값을 보려고 합니다",
            "ref.read": "값을 읽으려고 합니다",
        ]
        return titles[op] ?? "\(op)\(Korean.objectParticle(after: op)) 실행하려고 합니다"
    }

    static func modeTitle(_ mode: String) -> String {
        switch mode {
        case "exec": "실행할 때 넣기"
        case "proxy": "프록시"
        case "read": "값 읽기"
        default: mode
        }
    }
}

struct ApprovalRow: Hashable {
    let label: String
    let value: String
}

enum Korean {
    // 받침 있는 말 뒤에는 '을', 없는 말 뒤에는 '를'. 영문과 숫자는 읽는 소리로 정한다.
    static func objectParticle(after word: String) -> String {
        guard let last = word.unicodeScalars.last(where: { CharacterSet.alphanumerics.contains($0) }) else { return "를" }
        if (0xAC00...0xD7A3).contains(last.value) {
            return (last.value - 0xAC00) % 28 == 0 ? "를" : "을"
        }
        return "LMNRlmnr013678".unicodeScalars.contains(last) ? "을" : "를"
    }
}
