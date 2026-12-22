import Foundation
import UserNotifications

public struct ItemReminder: Decodable, Equatable, Sendable {
    public enum Reason: String, Decodable, Sendable {
        case expires
        case remind
    }

    public let item: String
    public let title: String
    public let field: String
    public let label: String
    public let day: Int
    public let reason: Reason

    public var date: Date {
        Date(timeIntervalSince1970: TimeInterval(day) * 86_400)
    }
}

// 만료일과 알림 날짜를 기기 알림으로 건다. 거는 쪽은 이 기기뿐이라 다른 기기와 겹쳐도 각자 한 번씩 울린다.
@MainActor
public final class ReminderScheduler {
    public static let leadDaysKey = "expiryLeadDays"
    static let prefix = "vault.reminder."
    // 시스템이 앱마다 쌓아 두는 예약 알림 수에 한도가 있다.
    static let limit = 60

    private var scheduled: (reminders: [ItemReminder], lead: Int)?

    public init() {}

    public struct Planned: Equatable, Sendable {
        public let id: String
        public let title: String
        public let body: String
        public let fire: Date
    }

    public static func plan(_ reminders: [ItemReminder], leadDays: Int, now: Date, calendar: Calendar) -> [Planned] {
        var out: [Planned] = []
        let utc = TimeZone(identifier: "UTC") ?? .gmt
        for reminder in reminders {
            let lead: [Int]
            switch reminder.reason {
            case .expires where leadDays < 0: continue
            case .expires: lead = leadDays > 0 ? [leadDays, 0] : [0]
            case .remind: lead = [0]
            }
            let parts = Calendar(identifier: .gregorian).dateComponents(in: utc, from: reminder.date)
            guard let base = calendar.date(from: DateComponents(year: parts.year, month: parts.month, day: parts.day, hour: 9)) else {
                continue
            }
            for before in lead {
                guard let fire = calendar.date(byAdding: .day, value: -before, to: base), fire > now else { continue }
                let body =
                    switch (reminder.reason, before) {
                    case (.expires, 0): "\(reminder.label) 오늘 만료"
                    case (.expires, _): "\(reminder.label) \(before)일 뒤 만료"
                    case (.remind, _): reminder.label
                    }
                let id = "\(prefix)\(reminder.item).\(reminder.field).\(before)"
                out.append(Planned(id: id, title: reminder.title, body: body, fire: fire))
            }
        }
        return Array(out.sorted { $0.fire < $1.fire }.prefix(limit))
    }

    public func schedule(_ reminders: [ItemReminder]) async {
        let lead = UserDefaults.standard.object(forKey: Self.leadDaysKey) as? Int ?? 30
        if let scheduled, scheduled.reminders == reminders, scheduled.lead == lead { return }
        scheduled = (reminders, lead)
        let center = UNUserNotificationCenter.current()
        let planned = Self.plan(reminders, leadDays: lead, now: .now, calendar: .current)
        let pending = await center.pendingNotificationRequests().map(\.identifier).filter { $0.hasPrefix(Self.prefix) }
        center.removePendingNotificationRequests(withIdentifiers: pending)
        guard !planned.isEmpty, (try? await center.requestAuthorization(options: [.alert, .sound])) == true else { return }
        for entry in planned {
            let content = UNMutableNotificationContent()
            content.title = entry.title
            content.body = entry.body
            content.threadIdentifier = "reminders"
            let at = Calendar.current.dateComponents([.year, .month, .day, .hour, .minute], from: entry.fire)
            let trigger = UNCalendarNotificationTrigger(dateMatching: at, repeats: false)
            try? await center.add(UNNotificationRequest(identifier: entry.id, content: content, trigger: trigger))
        }
    }
}
