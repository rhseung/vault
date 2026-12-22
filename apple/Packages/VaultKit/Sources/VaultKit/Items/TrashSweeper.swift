import Foundation

// 30일 지난 휴지통 비우기는 그 금고의 최신을 CloudKit에서 받은 뒤에만 한다. 다른 기기에서 복원한 항목을
// 이 기기의 오래된 사본만 보고 영구 삭제하면 그 묘비가 모든 기기에서 이긴다.
public enum TrashSweeper {
    public static let keepDays = 30

    public static func oldTrash(in engine: VaultEngine) -> [Data] {
        (try? engine.run("item.empty-trash", input: EmptyTrashInput(olderThanDays: keepDays)))?.effects ?? []
    }

    #if !os(watchOS)
    // 잠긴 동안 받은 레코드는 코어가 거절하고 캐시에만 남으므로, 받은 뒤 캐시를 코어에 다시 넣고 나서 비운다.
    // 공유 금고는 새 금고 키를 받은 뒤(acceptKnownSenders 뒤)에 부른다.
    @discardableResult
    public static func sweep(_ engine: VaultEngine, after sync: VaultSync) async -> Bool {
        // 엔진이 아직 시작되지 않았으면 syncNow가 아무것도 받지 않고 성공한다.
        await sync.start()
        guard (try? await sync.syncNow()) != nil else { return false }
        // 새 키로 봉인돼 아직 열지 못한 레코드가 있으면 그 안에 복원본이 있을 수 있어 비우지 않는다.
        guard await sync.loadCache() == 0, engine.isUnlocked else { return false }
        let effects = oldTrash(in: engine)
        guard !effects.isEmpty else { return false }
        await sync.record(effects: effects)
        return true
    }
    #endif
}

private struct EmptyTrashInput: Encodable {
    let olderThanDays: Int

    enum CodingKeys: String, CodingKey {
        case olderThanDays = "older_than_days"
    }
}
