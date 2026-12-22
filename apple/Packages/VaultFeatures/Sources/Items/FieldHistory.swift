import Foundation

struct FieldRevision: Decodable, Identifiable, Equatable {
    let value: String
    let atMs: UInt64
    let counter: UInt32
    let device: String

    var id: String { "\(atMs)-\(counter)-\(device)" }
    var date: Date { Date(timeIntervalSince1970: TimeInterval(atMs) / 1000) }
}

extension ItemsModel {
    // 비밀번호처럼 숨긴 칸 중 기록을 남기는 칸. 맨 앞 칸을 메뉴에 건다.
    var historyField: ItemDetail.Field? {
        detail?.fields.first { ["password", "concealed", "pin", "totp"].contains($0.kind) }
    }

    func fieldHistory(_ field: String, approved: Bool = false) -> [FieldRevision] {
        guard let selection else { return [] }
        let result = try? engine.run("item.history", input: HistoryInput(id: selection, field: field), approved: approved)
        return result.flatMap { try? decoder.decode(HistoryOutput.self, from: $0.output).entries } ?? []
    }

    func restore(_ revision: FieldRevision, field: String) {
        guard let selection else { return }
        let input = RestoreInput(
            id: selection,
            field: field,
            atMs: revision.atMs,
            counter: revision.counter,
            device: revision.device
        )
        perform { record(try engine.run("item.history-restore", input: input).effects) }
        revealed[field] = nil
    }
}

private struct HistoryInput: Encodable {
    let id: String
    let field: String
}

private struct HistoryOutput: Decodable {
    let entries: [FieldRevision]
}

private struct RestoreInput: Encodable {
    let id: String
    let field: String
    let atMs: UInt64
    let counter: UInt32
    let device: String

    enum CodingKeys: String, CodingKey {
        case id, field, counter, device
        case atMs = "at_ms"
    }
}
