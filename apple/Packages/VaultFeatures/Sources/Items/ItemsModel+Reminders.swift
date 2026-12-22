import Foundation
import VaultKit

extension ItemsModel {
    func reminders() -> [ItemReminder] {
        struct Output: Decodable { let reminders: [ItemReminder] }
        guard let result = try? personal.engine.run("item.reminders", input: RemindersInput()) else { return [] }
        return (try? decoder.decode(Output.self, from: result.output).reminders) ?? []
    }

    func scheduleReminders() {
        guard let remind else { return }
        let list = reminders()
        Task { await remind(list) }
    }
}

private struct RemindersInput: Encodable {}
