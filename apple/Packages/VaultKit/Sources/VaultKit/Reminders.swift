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

    private var scheduled: [Planned]?
    private var latest: [ItemReminder]?
    private var lead = ReminderScheduler.currentLead
    private var running: Task<Void, Never>?
    private var observer: NSObjectProtocol?
    private static let foreground = ForegroundPresenter()

    public init() {
        UNUserNotificationCenter.current().delegate = Self.foreground
        observer = NotificationCenter.default.addObserver(forName: UserDefaults.didChangeNotification, object: nil, queue: .main) {
            [weak self] _ in
            MainActor.assumeIsolated { self?.leadChanged() }
        }
    }

    static var currentLead: Int { UserDefaults.standard.object(forKey: leadDaysKey) as? Int ?? 30 }

    // 설정에서 며칠 전에 알릴지 바꾸면 목록을 다시 읽지 않아도 바로 다시 건다.
    // 잠긴 채 연 설정에서 "안 함"을 고르면 목록이 없어도 전에 걸어 둔 만료 알림을 지운다.
    private func leadChanged() {
        guard Self.currentLead != lead else { return }
        if let latest {
            Task { await schedule(latest) }
        } else if Self.currentLead < 0 {
            lead = Self.currentLead
            Task {
                let center = UNUserNotificationCenter.current()
                let expires = "\(Self.prefix)\(ItemReminder.Reason.expires.rawValue)."
                let expiring = await center.pendingNotificationRequests().map(\.identifier).filter { $0.hasPrefix(expires) }
                center.removePendingNotificationRequests(withIdentifiers: expiring)
            }
        }
    }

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
            var gregorian = Calendar(identifier: .gregorian)
            gregorian.timeZone = calendar.timeZone
            let parts = Calendar(identifier: .gregorian).dateComponents(in: utc, from: reminder.date)
            guard let base = gregorian.date(from: DateComponents(year: parts.year, month: parts.month, day: parts.day, hour: 9)) else {
                continue
            }
            for before in lead {
                guard let fire = gregorian.date(byAdding: .day, value: -before, to: base), fire > now else { continue }
                let body =
                    switch (reminder.reason, before) {
                    case (.expires, 0): "\(reminder.label) 오늘 만료"
                    case (.expires, _): "\(reminder.label) \(before)일 뒤 만료"
                    case (.remind, _): reminder.label
                    }
                let id = "\(prefix)\(reminder.reason.rawValue).\(reminder.item).\(reminder.field).\(before)"
                out.append(Planned(id: id, title: reminder.title, body: body, fire: fire))
            }
        }
        return Array(out.sorted { $0.fire < $1.fire }.prefix(limit))
    }

    // 호출이 겹치면 옛 목록이 나중에 등록될 수 있어 차례로 처리한다.
    public func schedule(_ reminders: [ItemReminder]) async {
        latest = reminders
        let previous = running
        let task = Task { @MainActor in
            await previous?.value
            await self.apply(reminders)
        }
        running = task
        await task.value
    }

    private func apply(_ reminders: [ItemReminder]) async {
        lead = Self.currentLead
        let planned = Self.plan(reminders, leadDays: lead, now: .now, calendar: .current)
        if scheduled == planned { return }
        let center = UNUserNotificationCenter.current()
        let pending = await center.pendingNotificationRequests().map(\.identifier).filter { $0.hasPrefix(Self.prefix) }
        center.removePendingNotificationRequests(withIdentifiers: pending)
        if planned.isEmpty {
            scheduled = planned
            return
        }
        // 권한이 없으면 기록하지 않아, 나중에 허용하면 다음 확인 때 다시 건다.
        guard (try? await center.requestAuthorization(options: [.alert, .sound])) == true else {
            scheduled = nil
            return
        }
        var failed = false
        for entry in planned {
            let content = UNMutableNotificationContent()
            content.title = entry.title
            content.body = entry.body
            content.threadIdentifier = "reminders"
            let at = Calendar.current.dateComponents([.year, .month, .day, .hour, .minute], from: entry.fire)
            let trigger = UNCalendarNotificationTrigger(dateMatching: at, repeats: false)
            do {
                try await center.add(UNNotificationRequest(identifier: entry.id, content: content, trigger: trigger))
            } catch {
                failed = true
            }
        }
        scheduled = failed ? nil : planned
    }
}

// 앱이 앞에 떠 있어도 알림을 보이게 한다. 한 번만 울리는 알림이라 넘기면 그날 놓친다.
private final class ForegroundPresenter: NSObject, UNUserNotificationCenterDelegate {
    func userNotificationCenter(
        _ center: UNUserNotificationCenter,
        willPresent notification: UNNotification,
        withCompletionHandler completionHandler: @escaping (UNNotificationPresentationOptions) -> Void
    ) {
        completionHandler([.banner, .list, .sound])
    }
}
