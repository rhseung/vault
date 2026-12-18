import Foundation
import Testing

@testable import VaultKit

struct AddressSearchTests {
    private let sample = Data(
        """
        {"results":{"common":{"errorCode":"0","errorMessage":"정상","totalCount":"1"},
        "juso":[{"roadAddr":"경기도 화성시 정남면 봉정로2번길 45 (괘랑리)",
        "roadAddrPart1":"경기도 화성시 정남면 봉정로2번길 45","roadAddrPart2":" (괘랑리)",
        "jibunAddr":"경기도 화성시 정남면 괘랑리 1","engAddr":"45, Bongjeong-ro 2beon-gil, Jeongnam-myeon, Hwaseong-si, Gyeonggi-do",
        "zipNo":"18280","bdNm":""}]}}
        """.utf8
    )

    @Test func readsRoadJibunAndEnglishAddresses() throws {
        let matches = try AddressSearch.decode(sample)
        #expect(matches.count == 1)
        #expect(matches.first?.postalCode == "18280")
        #expect(matches.first?.road == "경기도 화성시 정남면 봉정로2번길 45")
        #expect(matches.first?.extra == "괘랑리")
        #expect(matches.first?.latin.hasPrefix("45, Bongjeong-ro") == true)
    }

    @Test func buildsTheFieldValue() throws {
        let value = try #require(try AddressSearch.decode(sample).first).value(detail: "101동 1203호")
        #expect(value.contains("\"detail\":\"101동 1203호\""))
        #expect(value.contains("\"country\":\"KR\""))
    }

    @Test func surfacesServiceErrors() {
        let failure = Data(#"{"results":{"common":{"errorCode":"E0001","errorMessage":"승인되지 않은 KEY"},"juso":null}}"#.utf8)
        #expect(throws: AddressSearch.Failure.service(code: "E0001")) {
            try AddressSearch.decode(failure)
        }
    }
}
