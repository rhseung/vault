import Foundation
import VaultKit

extension ItemsModel {
    func sorted(_ items: [ItemSummary]) -> [ItemSummary] {
        switch sort {
        case .title:
            items.sorted { $0.title.localizedStandardCompare($1.title) == .orderedAscending }
        case .updated:
            items.sorted { ($0.updatedMs ?? 0) > ($1.updatedMs ?? 0) }
        }
    }

    public var isArchived: Bool {
        detail?.archivedMs != nil
    }

    func archive(_ archived: Bool = true) {
        guard let id = selection else { return }
        perform { record(try engine.run("item.archive", input: ArchiveInput(id: id, archived: archived)).effects) }
    }

    // 복제본의 파일 칸은 원래 항목의 첨부를 가리키므로, 파일을 새 항목 키로 다시 봉인해 새 첨부로 바꾼다.
    func duplicate() async {
        guard let detail else { return }
        do {
            let result = try engine.run("item.duplicate", input: DuplicateInput(id: detail.id, title: "\(detail.title) 사본"))
            record(result.effects)
            let copy = try decoder.decode(DuplicateOutput.self, from: result.output).id
            var moved: [String: String] = [:]
            for field in detail.fields {
                guard var file = field.file, let old = file.attachment, let files else { continue }
                let data = try await files.open(old, of: detail.id)
                let id = UUID().uuidString.replacingOccurrences(of: "-", with: "").lowercased()
                try await files.attach(data, id: id, to: copy)
                file.attachment = id
                moved[field.id] = String(bytes: try JSONEncoder().encode(file), encoding: .utf8) ?? ""
            }
            if !moved.isEmpty {
                record(try engine.run("item.edit", input: EditFields(id: copy, fields: moved)).effects)
            }
            filter = filter == .archive || filter == .trash ? .all : filter
            selection = copy
            failure = nil
        } catch {
            failure = "\(detail.title) 복제하지 못함"
        }
        reload()
    }
}

private struct ArchiveInput: Encodable {
    let id: String
    let archived: Bool
}

private struct DuplicateInput: Encodable {
    let id: String
    let title: String
}

private struct DuplicateOutput: Decodable {
    let id: String
}

private struct EditFields: Encodable {
    let id: String
    let fields: [String: String]
}
