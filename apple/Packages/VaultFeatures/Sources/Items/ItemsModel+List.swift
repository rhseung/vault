import Foundation
import VaultKit

extension ItemsModel {
    static let favoritesFirstKey = "favoritesFirst"

    func moveSelection(by offset: Int) {
        let ids = items.map(\.id)
        guard !ids.isEmpty else { return }
        let current = selection.flatMap(ids.firstIndex(of:)) ?? (offset > 0 ? -1 : ids.count)
        selection = ids[min(max(current + offset, 0), ids.count - 1)]
    }

    // 우클릭한 줄이 고른 묶음 밖이면 그 줄 하나만 고른다. Finder와 같다.
    func target(_ id: String) {
        guard !picked.contains(id) || picked.count < 2 else { return }
        selection = id
        picked = []
    }

    // 끌어 옮기는 값은 고른 항목들의 ID를 줄바꿈으로 이은 글이다.
    func dragged(_ id: String) -> String {
        (picked.contains(id) ? pickedIDs : [id]).joined(separator: "\n")
    }

    // 보관함 목록에서 끌어 온 항목은 summaries에 없어 지금 목록에서 태그를 찾는다. 처리할 항목이 없으면 놓기를 거절한다.
    @discardableResult
    func addTag(_ tag: String, to payload: [String]) -> Bool {
        let ids = payload.flatMap { $0.split(separator: "\n").map(String.init) }
        reload()
        let known = ids.compactMap { id in summaries[id] ?? items.first { $0.id == id } }
        guard !known.isEmpty else { return false }
        perform {
            for item in known where !item.tags.contains(tag) {
                record(try engine.run("item.edit", input: TagsInput(id: item.id, tags: item.tags + [tag])).effects)
            }
        }
        return true
    }

    func move(_ payload: [String], to vault: String?) async {
        let ids = Set(payload.flatMap { $0.split(separator: "\n").map(String.init) })
        guard !ids.isEmpty, vault != self.vault else { return }
        picked = ids
        await move(to: vault)
    }

    // 같은 금고를 쓰되 고른 항목만 따로 갖는 모델. 항목을 새 창에 띄울 때 쓴다.
    // 창에서 기록하면 메인도 다시 읽고, 메인이 다시 읽으면 창도 따라 읽는다.
    // 창은 연 금고의 엔진을 쥔다. 메인 창이 다른 금고로 바뀌어도, 항목이 다른 금고로 옮겨져도 창이 가리키는 곳은 그대로다.
    // 공유 금고를 아직 못 찾으면(창 복원이 첫 잠금 해제보다 먼저 올 때) 만들지 않는다. 창이 금고 목록이 채워지면 다시 부른다.
    func window(for key: ItemWindowKey) -> ItemsModel? {
        let binding: VaultBinding? =
            if let vault = key.vault {
                resolve(vault)
            } else {
                VaultBinding(engine: personal.engine, files: personalFiles, record: personal.record)
            }
        guard let binding else { return nil }
        let record = binding.record
        let model = ItemsModel(
            engine: binding.engine,
            record: { [weak self] effects in
                record(effects)
                self?.reload()
            },
            copier: copier,
            breaches: breaches
        )
        model.files = binding.files
        model.pinned = key.item
        model.selection = key.item
        model.reload()
        windows.add(model)
        return model
    }

    func windowKey(_ item: String) -> ItemWindowKey {
        ItemWindowKey(vault: vault, item: item)
    }

    func favoritesFirst(_ items: [ItemSummary]) -> [ItemSummary] {
        guard UserDefaults.standard.bool(forKey: Self.favoritesFirstKey) else { return items }
        return items.filter(\.favorite) + items.filter { !$0.favorite }
    }
}

public struct ItemWindowKey: Codable, Hashable, Sendable {
    public let vault: String?
    public let item: String
}

private struct TagsInput: Encodable {
    let id: String
    let tags: [String]
}
