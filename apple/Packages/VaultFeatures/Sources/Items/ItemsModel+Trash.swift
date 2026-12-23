import Foundation
import VaultKit

extension ItemsModel {
    func emptyTrash() {
        perform {
            record(try engine.run("item.empty-trash", input: EmptyTrashInput(olderThanDays: nil)).effects)
        }
    }

    // 개인 금고는 화면에 다른 금고가 열려 있어도 개인 금고 엔진으로 비운다. 공유 금고는 SharedVaults가 동기화한 뒤 비운다.
    public func sweepTrash(syncing sync: VaultSync?) {
        guard let sync else { return }
        let engine = personal.engine
        Task {
            await TrashSweeper.sweep(engine, after: sync)
            // 비운 것이 없어도 동기화로 받은 항목은 여기서 처음 목록에 들어온다.
            if engine.isUnlocked { reload() }
        }
    }

    // 새로 만든 항목을 저장 없이 닫으면 빈 항목을 남기지 않는다.
    func discardNewItem() {
        guard draft?.isNew == true, let id = selection else { return }
        draft = nil
        perform {
            record(try engine.run("item.purge", input: PurgeInput(id: id)).effects)
        }
    }
}

private struct EmptyTrashInput: Encodable {
    let olderThanDays: Int?

    enum CodingKeys: String, CodingKey {
        case olderThanDays = "older_than_days"
    }
}

private struct PurgeInput: Encodable {
    let id: String
}
