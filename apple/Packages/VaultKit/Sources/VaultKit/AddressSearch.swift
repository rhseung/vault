import Foundation

// 행정안전부 도로명주소 검색 API(business.juso.go.kr).
// 결과에 영문 주소(engAddr)가 함께 와서 영문 변환을 따로 부르지 않는다.
public struct AddressSearch: Sendable {
    public struct Match: Sendable, Equatable {
        public let postalCode: String
        public let road: String
        public let jibun: String
        public let extra: String
        public let latin: String
        public let building: String

        // vault-core PostalAddress 값(JSON)으로 바꾼다. 상세주소는 사용자가 따로 친다.
        public func value(detail: String) throws -> String {
            let address = Value(
                postalCode: postalCode,
                road: road,
                jibun: jibun,
                detail: detail,
                extra: extra,
                latin: latin
            )
            let encoder = JSONEncoder()
            encoder.outputFormatting = .sortedKeys
            guard let text = String(bytes: try encoder.encode(address), encoding: .utf8) else { throw Failure.malformed }
            return text
        }
    }

    public enum Failure: Error, Equatable {
        case service(code: String)
        case malformed
    }

    private struct Value: Encodable {
        let country = "KR"
        let postalCode: String
        let road: String
        let jibun: String
        let detail: String
        let extra: String
        let latin: String
    }

    private let key: String
    private let session: URLSession
    private static let endpoint = URL(string: "https://business.juso.go.kr/addrlink/addrLinkApi.do")

    public init(key: String, session: URLSession = .shared) {
        self.key = key
        self.session = session
    }

    public func search(_ keyword: String, page: Int = 1, perPage: Int = 20) async throws -> [Match] {
        guard let endpoint = Self.endpoint else { throw Failure.malformed }
        var components = URLComponents(url: endpoint, resolvingAgainstBaseURL: false)
        components?.queryItems = [
            URLQueryItem(name: "confmKey", value: key),
            URLQueryItem(name: "keyword", value: keyword),
            URLQueryItem(name: "currentPage", value: String(page)),
            URLQueryItem(name: "countPerPage", value: String(perPage)),
            URLQueryItem(name: "resultType", value: "json"),
        ]
        guard let url = components?.url else { throw Failure.malformed }
        let (data, _) = try await session.data(from: url)
        return try Self.decode(data)
    }

    static func decode(_ data: Data) throws -> [Match] {
        guard let response = try? JSONDecoder().decode(Response.self, from: data) else { throw Failure.malformed }
        let common = response.results.common
        guard common.errorCode == "0" else { throw Failure.service(code: common.errorCode) }
        return (response.results.juso ?? []).map { row in
            Match(
                postalCode: row.zipNo,
                road: row.roadAddrPart1.trimmingCharacters(in: .whitespaces),
                jibun: row.jibunAddr,
                extra: row.roadAddrPart2
                    .trimmingCharacters(in: .whitespaces)
                    .trimmingCharacters(in: CharacterSet(charactersIn: "()")),
                latin: row.engAddr,
                building: row.bdNm ?? ""
            )
        }
    }

    private struct Response: Decodable {
        let results: Results
    }

    private struct Results: Decodable {
        let common: Common
        let juso: [Row]?
    }

    private struct Common: Decodable {
        let errorCode: String
    }

    private struct Row: Decodable {
        let roadAddrPart1: String
        let roadAddrPart2: String
        let jibunAddr: String
        let engAddr: String
        let zipNo: String
        let bdNm: String?
    }
}
