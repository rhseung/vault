#if os(macOS)
import Foundation
import Testing
import VaultKit

@testable import Items

@MainActor
@Test func previewsAFileImportThenAppliesWithTheChosenDuplicates() throws {
    let model = try seededModel()
    let before = model.allCount
    let csv = """
        name,url,username,password,note
        GitHub,https://github.com,rhseung,fake-password-9,
        Vercel,https://vercel.com,rhseung,fake-password-8,
        """
    let received = try CredentialExchange.received(file: "Chrome Passwords.csv", data: Data(csv.utf8))
    model.review(received, from: "Chrome Passwords.csv")
    let review = try #require(model.importReview)
    #expect(review.preview.total == 2)
    #expect(review.preview.duplicates.map(\.existingTitle) == ["GitHub"])
    #expect(review.types.first?.count == 2)
    review.duplicates = .skip
    model.applyImport(review)
    #expect(review.phase == .done(1))
    #expect(model.allCount == before + 1)
}
#endif
