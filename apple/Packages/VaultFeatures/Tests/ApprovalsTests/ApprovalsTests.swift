#if os(macOS)
import Foundation
import Testing
import VaultKit

@testable import Approvals

func request(_ json: String) throws -> ApprovalRequest {
    let value = try JSONDecoder().decode(JSONValue.self, from: Data(json.utf8))
    return try #require(ApprovalRequest(value))
}

@Test func titlesUseTheRightParticle() {
    #expect(Korean.objectParticle(after: "GitHub 토큰") == "을")
    #expect(Korean.objectParticle(after: "비밀번호") == "를")
    #expect(Korean.objectParticle(after: "OPENAI_API_KEY") == "를")
    #expect(Korean.objectParticle(after: "DATABASE_URL") == "을")
    #expect(Korean.objectParticle(after: "S3") == "을")
}

@Test func describesAccessRequests() throws {
    let access = try request(
        #"{"id":"a1","kind":"access","agent":"claude-code","status":"pending","at_ms":1,"#
            + #""project":"/Users/me/dev/folio","secrets":["OPENAI_API_KEY"],"mode":"exec"}"#
    )
    #expect(access.title == "OPENAI_API_KEY를 쓰려고 합니다")
    #expect(access.agent == "claude-code")
    #expect(access.rows.map(\.label) == ["프로젝트", "방식"])
    #expect(access.rows.first?.value == "folio")
}

@Test func describesOpsWithoutValues() throws {
    let op = try request(#"{"id":"b2","kind":"op","agent":"codex","at_ms":1,"op":"item.create","title":"Stripe","fields":["password"]}"#)
    #expect(op.title == "항목을 만들려고 합니다")
    #expect(op.rows.map(\.value) == ["Stripe", "password"])
}

@Test func asksBeforeFillingACard() throws {
    let fill = try request(#"{"id":"c3","kind":"fill","at_ms":1,"op":"daemon.fill","title":"현대카드","site":"shop.example.com"}"#)
    #expect(fill.title == "현대카드를 채우려고 합니다")
    #expect(fill.rows.map(\.value) == ["shop.example.com", "현대카드"])
}
#endif
