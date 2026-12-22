import Foundation
import Testing

@testable import VaultKit

@MainActor
@Test func plansExpiryAndReminderNotifications() throws {
    var calendar = Calendar(identifier: .gregorian)
    calendar.timeZone = try #require(TimeZone(identifier: "Asia/Seoul"))
    // 2027-02-28과 2027-01-15
    let card = ItemReminder(item: "c", title: "카드", field: "expiry", label: "만료일", day: 20_877, reason: .expires)
    let domain = ItemReminder(item: "d", title: "도메인", field: "f1", label: "갱신 알림", day: 20_833, reason: .remind)
    let now = try #require(calendar.date(from: DateComponents(year: 2027, month: 1, day: 1)))
    let planned = ReminderScheduler.plan([card, domain], leadDays: 30, now: now, calendar: calendar)
    #expect(planned.map(\.body) == ["갱신 알림", "만료일 30일 뒤 만료", "만료일 오늘 만료"])
    let first = calendar.dateComponents([.month, .day, .hour], from: planned[0].fire)
    #expect(first == DateComponents(month: 1, day: 15, hour: 9))
    let off = ReminderScheduler.plan([card, domain], leadDays: -1, now: now, calendar: calendar)
    #expect(off.map(\.title) == ["도메인"])
}
