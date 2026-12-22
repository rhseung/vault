#if os(macOS)
import Foundation
import Testing
import VaultKit

@testable import Activity

func entry(_ index: Int, _ json: String) throws -> ActivityEntry {
    ActivityEntry(index: index, try JSONDecoder().decode(JSONValue.self, from: Data(json.utf8)))
}

@Test func entriesNameSecretsNotValues() throws {
    let used = try entry(
        0,
        #"{"at_ms":1766000000000,"agent":"claude-code","op":"daemon.use","outcome":"ok","#
            + #""detail":{"secrets":["OPENAI_API_KEY","DATABASE_URL"]}}"#
    )
    #expect(used.subject == "OPENAI_API_KEY, DATABASE_URL")
    let read = try entry(
        1,
        #"{"at_ms":1766000000000,"agent":null,"op":"ref.read","outcome":"ok","#
            + #""detail":{"ref":"vault://dev/github/token"}}"#
    )
    #expect(read.subject == "vault://dev/github/token")
    #expect(read.agent == nil)
}
#endif
