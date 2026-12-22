#if !os(watchOS)
import Foundation
import Testing

@testable import VaultKit

struct CredentialIdentitiesTests {
    private let identities: ProviderIdentities = {
        let json = """
            {"passwords":[
            {"item":"a","service":"github.com","match":"domain","user":"octo"},
            {"item":"b","service":"https://gist.github.com","match":"host","user":"gist"},
            {"item":"c","service":"https://example.com/admin","match":"exact","user":"admin"}],
            "passkeys":[],"codes":[]}
            """
        return (try? JSONDecoder().decode(ProviderIdentities.self, from: Data(json.utf8)))
            ?? ProviderIdentities(passwords: [], passkeys: [], codes: [])
    }()

    @Test func followsTheMatchModeOfEachWebsite() {
        #expect(identities.passwords(for: ["https://gist.github.com/new"]).map(\.item) == ["a", "b"])
        #expect(identities.passwords(for: ["https://github.com/login"]).map(\.item) == ["a"])
        #expect(identities.passwords(for: ["https://example.com/admin/"]).map(\.item) == ["c"])
        #expect(identities.passwords(for: ["https://example.com/"]).isEmpty)
        #expect(identities.passwords(for: ["https://gist.github.com:8443/"]).map(\.item) == ["a"])
    }
}
#endif
