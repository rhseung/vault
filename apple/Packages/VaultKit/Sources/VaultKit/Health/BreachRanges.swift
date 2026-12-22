import Foundation

// Have I Been Pwned Pwned Passwords 범위 조회. SHA-1 앞 다섯 글자만 보내고 같은 접두사의 뒷부분 목록을 받는다.
// Add-Padding을 켜서 응답 크기로도 접두사가 드러나지 않게 한다.
public struct BreachRanges: Sendable {
    public typealias Fetch = @Sendable (URLRequest) async throws -> Data

    private let fetch: Fetch

    public init(fetch: @escaping Fetch = { request in try await URLSession.shared.data(for: request).0 }) {
        self.fetch = fetch
    }

    public func ranges(for prefixes: [String]) async -> [String: String] {
        await withTaskGroup(of: (String, String?).self) { group in
            for prefix in Set(prefixes) where Self.valid(prefix) {
                group.addTask {
                    guard let url = URL(string: "https://api.pwnedpasswords.com/range/\(prefix)") else { return (prefix, nil) }
                    var request = URLRequest(url: url)
                    request.setValue("true", forHTTPHeaderField: "Add-Padding")
                    let data = try? await fetch(request)
                    return (prefix, data.flatMap { String(bytes: $0, encoding: .utf8) })
                }
            }
            var out: [String: String] = [:]
            for await (prefix, body) in group {
                if let body { out[prefix] = body }
            }
            return out
        }
    }

    // 알려진 사이트 유출 목록. 항목 정보는 보내지 않고 전체 목록을 받아 기기 안에서 맞춰 본다.
    public func siteBreaches() async -> [SiteBreach] {
        guard let url = URL(string: "https://haveibeenpwned.com/api/v3/breaches") else { return [] }
        var request = URLRequest(url: url)
        request.setValue("Vault", forHTTPHeaderField: "User-Agent")
        guard let data = try? await fetch(request), let listed = try? JSONDecoder().decode([Listed].self, from: data) else { return [] }
        return listed.compactMap { entry in
            guard let domain = entry.domain, !domain.isEmpty else { return nil }
            return SiteBreach(domain: domain.lowercased(), date: entry.breachDate)
        }
    }

    private struct Listed: Decodable {
        let domain: String?
        let breachDate: String

        enum CodingKeys: String, CodingKey {
            case domain = "Domain"
            case breachDate = "BreachDate"
        }
    }

    static func valid(_ prefix: String) -> Bool {
        prefix.count == 5 && prefix.allSatisfy(\.isHexDigit)
    }
}

public struct SiteBreach: Codable, Equatable, Sendable {
    public let domain: String
    public let date: String

    public init(domain: String, date: String) {
        self.domain = domain
        self.date = date
    }
}
