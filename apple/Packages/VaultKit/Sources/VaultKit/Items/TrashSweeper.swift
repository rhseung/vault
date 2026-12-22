import Foundation

// 30일 지난 휴지통 비우기는 그 금고의 최신을 CloudKit에서 받은 뒤에만 한다. 다른 기기에서 복원한 항목을
// 이 기기의 오래된 사본만 보고 영구 삭제하면 그 묘비가 모든 기기에서 이긴다.
public enum TrashSweeper {
    public static let keepDays = 30

    public static func oldTrash(in engine: VaultEngine) -> [Data] {
        (try? engine.run("item.empty-trash", input: Input(olderThanDays: keepDays)))?.effects ?? []
    }

    #if !os(watchOS)
    @discardableResult
    public static func sweep(_ engine: VaultEngine, after sync: VaultSync) async -> Bool {
        guard (try? await sync.syncNow()) != nil else { return false }
        let effects = oldTrash(in: engine)
        guard !effects.isEmpty else { return false }
        await sync.record(effects: effects)
        return true
    }
    #endif

    private struct Input: Encodable {
        let olderThanDays: Int

        enum CodingKeys: String, CodingKey {
            case olderThanDays = "older_than_days"
        }
    }
}
