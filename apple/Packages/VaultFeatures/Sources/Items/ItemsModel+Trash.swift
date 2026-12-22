import Foundation
import VaultKit

extension ItemsModel {
    static let trashKeepDays = 30

    func emptyTrash() {
        perform {
            record(try engine.run("item.empty-trash", input: EmptyTrashInput(olderThanDays: nil)).effects)
        }
    }

    // 휴지통에 30일 넘게 있던 항목은 열 때마다 지운다. 다른 기기에도 묘비로 퍼진다.
    // 30일 지난 휴지통 비우기는 CloudKit에서 최신을 받은 뒤에만 한다. 다른 기기에서 복원한 항목을
    // 이 기기의 오래된 사본만 보고 영구 삭제하면 그 묘비가 모든 기기에서 이긴다.
    public func sweepTrash(after sync: @MainActor () async throws -> Void) async {
        guard (try? await sync()) != nil else { return }
        sweepOldTrash()
        reload()
    }

    func sweepOldTrash() {
        guard let result = try? engine.run("item.empty-trash", input: EmptyTrashInput(olderThanDays: Self.trashKeepDays)),
            !result.effects.isEmpty
        else { return }
        record(result.effects)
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
