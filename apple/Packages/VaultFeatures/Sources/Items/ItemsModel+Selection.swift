import Foundation
import VaultKit

public enum PickMode {
    case toggle
    case range
}

extension ItemsModel {
    public var isPickingMany: Bool { picked.count > 1 }

    // 고른 항목을 목록 순서대로. 여럿을 고르지 않았으면 지금 항목 하나.
    var pickedIDs: [String] {
        guard !picked.isEmpty else { return selection.map { [$0] } ?? [] }
        return items.map(\.id).filter(picked.contains)
    }

    func pick(_ id: String, mode: PickMode) {
        var next = picked.isEmpty ? Set(selection.map { [$0] } ?? []) : picked
        switch mode {
        case .toggle:
            if next.contains(id) { next.remove(id) } else { next.insert(id) }
        case .range:
            let ids = items.map(\.id)
            guard let anchor = selection.flatMap(ids.firstIndex(of:)), let end = ids.firstIndex(of: id) else { return }
            next = Set(ids[min(anchor, end)...max(anchor, end)])
        }
        picked = next
    }

    func trashPicked() {
        let ids = pickedIDs
        perform {
            for id in ids { record(try engine.run("item.trash", input: PickedID(id: id)).effects) }
        }
    }

    func restorePicked() {
        let ids = pickedIDs
        perform {
            for id in ids { record(try engine.run("item.restore", input: PickedID(id: id)).effects) }
        }
    }

    func archivePicked(_ archived: Bool) {
        let ids = pickedIDs
        perform {
            for id in ids { record(try engine.run("item.archive", input: PickedArchive(id: id, archived: archived)).effects) }
        }
    }

    func favoritePicked(_ favorite: Bool) {
        let ids = pickedIDs
        perform {
            for id in ids { record(try engine.run("item.edit", input: PickedFavorite(id: id, favorite: favorite)).effects) }
        }
    }

    // 금고를 옮겨도 항목 ID와 기록은 그대로다. 파일은 옮긴 금고의 항목 키로 다시 봉인하고, 원래 금고에서는 영구 삭제한다.
    func move(to target: String?) async {
        guard target != vault else { return }
        let destination: (engine: VaultEngine, record: @MainActor ([Data]) -> Void, files: (any VaultFiles)?)
        if let target {
            guard let binding = resolve(target) else { return }
            destination = (binding.engine, binding.record, binding.files)
        } else {
            destination = (personal.engine, personal.record, personalFiles)
        }
        var problem: String?
        for id in pickedIDs {
            do {
                try await move(id, to: destination)
            } catch {
                problem = "\(summaries[id]?.title ?? "항목") 옮기지 못함"
            }
        }
        picked = []
        reload()
        failure = problem
    }

    private func move(
        _ id: String,
        to destination: (engine: VaultEngine, record: @MainActor ([Data]) -> Void, files: (any VaultFiles)?)
    ) async throws {
        let exported = try decoder.decode(Exported.self, from: engine.run("item.export", input: PickedID(id: id)).output)
        let detail = try decoder.decode(ItemDetail.self, from: engine.run("item.get", input: PickedID(id: id)).output)
        destination.record(try destination.engine.run("item.adopt", input: exported).effects)
        for field in detail.fields {
            guard let attachment = field.file?.attachment, let source = files, let target = destination.files else { continue }
            let data = try await source.open(attachment, of: id)
            try await target.attach(data, id: attachment, to: id)
        }
        record(try engine.run("item.purge", input: PickedID(id: id)).effects)
    }
}

private struct PickedID: Encodable {
    let id: String
}

private struct PickedArchive: Encodable {
    let id: String
    let archived: Bool
}

private struct PickedFavorite: Encodable {
    let id: String
    let favorite: Bool
}

private struct Exported: Codable {
    let item: String
}
