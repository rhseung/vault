import CryptoKit
import Foundation

// VaultCore XCFramework는 맥과 iOS 조각만 만들어 워치에는 없다. 워치가 하는 계산은 이 코드 하나뿐이라 Swift로 하고,
// HMAC은 CryptoKit 것을 쓴다. RFC 6238 시험 값으로 코어와 같은 결과인지 확인한다.
public struct Totp: Sendable, Equatable, CustomStringConvertible, CustomDebugStringConvertible {
    public enum Algorithm: String, Sendable {
        case sha1 = "SHA1"
        case sha256 = "SHA256"
        case sha512 = "SHA512"
    }

    private let secret: Data
    public let digits: Int
    public let period: Int
    public let algorithm: Algorithm

    public init(secret: Data, digits: Int = 6, period: Int = 30, algorithm: Algorithm = .sha1) {
        self.secret = secret
        self.digits = digits
        self.period = period
        self.algorithm = algorithm
    }

    public init?(uri: String) {
        guard let components = URLComponents(string: uri),
            components.scheme?.lowercased() == "otpauth",
            components.host?.lowercased() == "totp"
        else { return nil }
        let items = components.queryItems ?? []
        func value(_ name: String) -> String? {
            items.first { $0.name.lowercased() == name }?.value
        }
        guard let encoded = value("secret"), let secret = Base32.decode(encoded), !secret.isEmpty else { return nil }
        let digits = value("digits").flatMap(Int.init) ?? 6
        let period = value("period").flatMap(Int.init) ?? 30
        guard (6...8).contains(digits), period > 0 else { return nil }
        var algorithm = Algorithm.sha1
        if let name = value("algorithm") {
            guard let parsed = Algorithm(rawValue: name.uppercased()) else { return nil }
            algorithm = parsed
        }
        self.init(secret: secret, digits: digits, period: period, algorithm: algorithm)
    }

    public func code(at date: Date) -> String {
        let counter = Self.seconds(date) / UInt64(period)
        let message = withUnsafeBytes(of: counter.bigEndian) { Data($0) }
        let key = SymmetricKey(data: secret)
        let mac: [UInt8] =
            switch algorithm {
            case .sha1: Array(HMAC<Insecure.SHA1>.authenticationCode(for: message, using: key))
            case .sha256: Array(HMAC<SHA256>.authenticationCode(for: message, using: key))
            case .sha512: Array(HMAC<SHA512>.authenticationCode(for: message, using: key))
            }
        let offset = Int(mac[mac.count - 1] & 0x0f)
        let binary =
            UInt32(mac[offset] & 0x7f) << 24
            | UInt32(mac[offset + 1]) << 16
            | UInt32(mac[offset + 2]) << 8
            | UInt32(mac[offset + 3])
        let modulo = (0..<digits).reduce(UInt32(1)) { result, _ in result * 10 }
        let text = String(binary % modulo)
        return String(repeating: "0", count: digits - text.count) + text
    }

    public func remaining(at date: Date) -> Int {
        period - Int(Self.seconds(date) % UInt64(period))
    }

    public var description: String { "Totp(\(digits) digits, \(period)s)" }
    public var debugDescription: String { description }

    private static func seconds(_ date: Date) -> UInt64 {
        UInt64(max(0, date.timeIntervalSince1970))
    }
}

enum Base32 {
    private static let alphabet = Array("ABCDEFGHIJKLMNOPQRSTUVWXYZ234567")

    static func decode(_ text: String) -> Data? {
        var bits: UInt32 = 0
        var count = 0
        var out = Data()
        for character in text.uppercased() where character != "=" && character != " " && character != "-" {
            guard let index = alphabet.firstIndex(of: character) else { return nil }
            bits = (bits << 5) | UInt32(index)
            count += 5
            if count >= 8 {
                count -= 8
                out.append(UInt8((bits >> UInt32(count)) & 0xff))
            }
        }
        return out
    }
}
