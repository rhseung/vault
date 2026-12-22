import Foundation
import Testing

@testable import WatchLink

// RFC 6238 부록 B의 시험 값.
@Test(arguments: [
    (59.0, "94287082", Totp.Algorithm.sha1),
    (1_111_111_109.0, "07081804", .sha1),
    (1_234_567_890.0, "89005924", .sha1),
    (20_000_000_000.0, "65353130", .sha1),
    (59.0, "46119246", .sha256),
    (1_111_111_111.0, "67062674", .sha256),
    (59.0, "90693936", .sha512),
    (2_000_000_000.0, "38618901", .sha512),
])
func matchesTheRfcVectors(seconds: Double, expected: String, algorithm: Totp.Algorithm) {
    let seed =
        switch algorithm {
        case .sha1: "12345678901234567890"
        case .sha256: "12345678901234567890123456789012"
        case .sha512: "1234567890123456789012345678901234567890123456789012345678901234"
        }
    let totp = Totp(secret: Data(seed.utf8), digits: 8, algorithm: algorithm)
    #expect(totp.code(at: Date(timeIntervalSince1970: seconds)) == expected)
}

@Test func readsOtpauthLinks() throws {
    let totp = try #require(Totp(uri: "otpauth://totp/GitHub:octo?secret=JBSWY3DPEHPK3PXP&issuer=GitHub"))
    #expect(totp.digits == 6)
    #expect(totp.period == 30)
    #expect(totp.code(at: Date(timeIntervalSince1970: 0)) == "282760")
    #expect(totp.remaining(at: Date(timeIntervalSince1970: 10)) == 20)
    #expect(Totp(uri: "otpauth://hotp/x?secret=JBSWY3DPEHPK3PXP") == nil)
    #expect(Totp(uri: "otpauth://totp/x?secret=not*base32") == nil)
    #expect(Totp(uri: "otpauth://totp/x?secret=JBSWY3DPEHPK3PXP&algorithm=MD5") == nil)
}

@Test func hidesValuesWhenPrinted() {
    let payload = WatchPayload(
        codes: [WatchCode(id: "a", title: "GitHub", uri: "otpauth://totp/x?secret=FAKESECRET")],
        networks: [WatchNetwork(id: "b", title: "Home", ssid: "home", password: "fake-wifi-pass", security: "wpa2", hidden: false)],
        values: [WatchValue(id: "c", title: "Bank", label: "계좌 번호", value: "000-fake-000")]
    )
    let printed = String(describing: payload) + String(reflecting: payload)
    #expect(!printed.contains("FAKESECRET"))
    #expect(!printed.contains("fake-wifi-pass"))
    #expect(!printed.contains("000-fake-000"))
    #expect(!String(describing: Totp(uri: "otpauth://totp/x?secret=JBSWY3DPEHPK3PXP")).contains("JBSW"))
}

@Test func roundTrips() throws {
    let payload = WatchPayload(approvals: [WatchApproval(id: "r1", title: "GitHub 토큰을 쓰려고 합니다", agent: "claude")])
    #expect(try WatchPayload.decode(payload.encoded()) == payload)
    #expect(WatchPayload.empty.isEmpty)
    #expect(!payload.isEmpty)
}
