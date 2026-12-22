import Foundation
import Testing

@testable import VaultKit

@Test func widgetCodesFollowTheClock() throws {
    let code = WidgetCode(id: "a", title: "Example", uri: "otpauth://totp/x?secret=GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ&digits=8")
    let now = try #require(code.code(at: Date(timeIntervalSince1970: 59)))
    #expect(now.code == "94287082")
    #expect(now.remaining == 1)
    #expect(now.period == 30)
    #expect(WidgetCode(id: "b", title: "", uri: "https://example.com").code(at: .now) == nil)
}
