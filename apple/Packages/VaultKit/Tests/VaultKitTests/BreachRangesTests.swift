import Foundation
import Testing

@testable import VaultKit

@Test func asksOnlyForValidPrefixesWithPadding() async {
    let seen = Seen()
    let ranges = BreachRanges { request in
        await seen.add(request)
        return Data("0018A45C4D1DEF81644B54AB7F969B88D65:1\r\n".utf8)
    }
    let result = await ranges.ranges(for: ["5BAA6", "5BAA6", "not-hex"])
    #expect(result.keys.sorted() == ["5BAA6"])
    let requests = await seen.requests
    #expect(requests.count == 1)
    #expect(requests.first?.url?.absoluteString == "https://api.pwnedpasswords.com/range/5BAA6")
    #expect(requests.first?.value(forHTTPHeaderField: "Add-Padding") == "true")
}

private actor Seen {
    var requests: [URLRequest] = []

    func add(_ request: URLRequest) { requests.append(request) }
}

@Test func listsBreachedSitesWithDomains() async {
    let ranges = BreachRanges { _ in
        Data(#"[{"Domain":"Example.test","BreachDate":"2024-05-01"},{"Domain":"","BreachDate":"2020-01-01"}]"#.utf8)
    }
    let sites = await ranges.siteBreaches()
    #expect(sites == [SiteBreach(domain: "example.test", date: "2024-05-01")])
}
