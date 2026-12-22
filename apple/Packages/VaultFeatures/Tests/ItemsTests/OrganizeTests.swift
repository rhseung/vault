import Foundation
import Testing
import VaultKit

@testable import Items

@MainActor
@Test func archivesDuplicatesAndSorts() async throws {
    let model = try seededModel()
    let total = model.allCount
    model.selection = model.items.first { $0.title == "AWS" }?.id
    model.archive()
    #expect(model.allCount == total - 1)
    #expect(model.archiveCount == 1)
    model.filter = .archive
    #expect(model.items.map(\.title) == ["AWS"])
    model.selection = model.items.first?.id
    model.archive(false)
    #expect(model.archiveCount == 0)

    model.filter = .all
    model.selection = model.items.first { $0.title == "GitHub" }?.id
    await model.duplicate()
    #expect(model.allCount == total + 1)
    #expect(model.detail?.title == "GitHub 사본")

    model.sort = .title
    let titles = model.items.map(\.title)
    #expect(titles == titles.sorted { $0.localizedStandardCompare($1) == .orderedAscending })
}
