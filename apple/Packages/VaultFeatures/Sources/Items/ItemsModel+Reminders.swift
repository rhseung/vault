import Foundation
import VaultKit

extension ItemsModel {
    // 잠겨 있거나 읽지 못하면 nil을 돌려 이미 걸어 둔 알림을 지우지 않게 한다.
    func reminders() -> [ItemReminder]? {
        struct Output: Decodable { let reminders: [ItemReminder] }
        guard personal.engine.isUnlocked,
            let result = try? personal.engine.run("item.reminders", input: RemindersInput())
        else { return nil }
        return try? decoder.decode(Output.self, from: result.output).reminders
    }

    func scheduleReminders() {
        guard let remind else { return }
        guard let list = reminders() else { return }
        Task { await remind(list) }
    }
}

private struct RemindersInput: Encodable {}
