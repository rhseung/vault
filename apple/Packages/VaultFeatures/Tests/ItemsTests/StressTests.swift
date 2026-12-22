#if os(macOS)
import AppKit
import SwiftUI
import Testing
import VaultKit
import VaultUI

@testable import Items

private struct StressItem: Encodable {
    let type: String
    let title: String
    var fields: [String: String] = [:]
}

private struct TagInput: Encodable {
    let id: String
    let tags: [String]
}

private struct CreatedItem: Decodable {
    let id: String
}

private let longText = "아주 긴 제목을 가진 로그인 항목 Super Long Enterprise Single Sign-On Portal for Contractors"

// 배치가 깨지기 쉬운 값만 모은 금고: 칸이 없는 항목, 긴 글, 여러 줄 메모, 많은 태그.
@MainActor
func stressModel(empty: Bool = false) throws -> ItemsModel {
    let engine = VaultEngine(device: "test")
    let model = ItemsModel(engine: engine)
    model.reload()
    guard !empty else { return model }
    let note = (1...12).map { "\($0)번째 줄에 적은 가짜 메모" }.joined(separator: "\n")
    let items = [
        StressItem(type: "login", title: "ㅇㅇ"),
        StressItem(
            type: "login",
            title: longText,
            fields: [
                "username": "first.middle.last+really-long-alias@subdomain.department.example.com",
                "password": String(repeating: "fake-Pass9!", count: 8),
                "website": "https://login.accounts.subdomain.department.example.com/oauth/authorize?client=vault",
                "otp": "otpauth://totp/Long?secret=JBSWY3DPEHPK3PXP",
                "notes": note,
            ]
        ),
        StressItem(type: "secure-note", title: "메모", fields: ["notes": note]),
        StressItem(type: "blank", title: ""),
    ]
    var ids: [String] = []
    for item in items {
        let output = try engine.run("item.create", input: item).output
        ids.append(try JSONDecoder().decode(CreatedItem.self, from: output).id)
    }
    let tags = (1...14).map { "태그 이름 \($0)" }
    _ = try engine.run("item.edit", input: TagInput(id: ids[1], tags: tags))
    model.reload()
    return model
}

@MainActor
private func window(_ model: ItemsModel) -> some View {
    VaultWindow(model: model, opaque: true)
}

@MainActor
@Test func searchingLeavesTheSidebarAlone() throws {
    let model = try stressModel()
    let tags = model.tags
    model.query = "없는 검색어"
    #expect(model.items.isEmpty)
    #expect(model.allCount == 4)
    #expect(model.twoFactorCount == 1)
    #expect(model.tags == tags)
    #expect(tags.prefix(3) == ["태그 이름 1", "태그 이름 2", "태그 이름 3"])
}

// 태그가 넘쳐 스크롤해도 위의 카드와 아래의 휴지통은 제자리에 있어야 한다.
@MainActor
@Test func sidebarKeepsCardsAndTrashInPlace() throws {
    let model = try stressModel()
    let size = CGSize(width: Tokens.Size.sidebar, height: 480)
    let view = VaultSidebar(model: model).background(.token(Tokens.Colors.background))
    let top = try liveRender(view, size: size, scheme: .light, scale: 1)
    let end = try liveRender(view, size: size, scheme: .light, scale: 1, scrolled: true)
    let moved = try #require(changedRows(top, end), "스크롤되지 않음")
    #expect(moved.lowerBound > 120, "카드가 움직임: \(moved.lowerBound)")
    #expect(moved.upperBound < 480 - 32, "휴지통이 움직임: \(moved.upperBound)")
}

private func changedRows(_ first: NSBitmapImageRep, _ second: NSBitmapImageRep) -> ClosedRange<Int>? {
    guard let left = first.bitmapData, let right = second.bitmapData, first.bytesPerRow == second.bytesPerRow else { return nil }
    let changed = (0..<first.pixelsHigh)
        .filter { y in
            (0..<first.bytesPerRow).contains { abs(Int(left[y * first.bytesPerRow + $0]) - Int(right[y * first.bytesPerRow + $0])) > 6 }
        }
    guard let low = changed.first, let high = changed.last else { return nil }
    return low...high
}

// 내용이 가운데로 밀리거나 옆으로 넘치면 상세 칸의 좌우 여백에 무언가 그려진다.
@MainActor
@Test(arguments: [Tokens.Size.windowMinWidth, Tokens.Size.windowWidth])
func detailKeepsItsMargins(windowWidth: Double) throws {
    let model = try stressModel()
    let width = windowWidth - Tokens.Size.sidebar - ItemListColumn.width - 1 - Tokens.Size.panelInset
    #expect(model.items.count == 4)
    for item in model.items {
        model.selection = item.id
        try expectMargins(model, width: width, "\(item.title) 상세")
        model.beginEditing()
        try expectMargins(model, width: width, "\(item.title) 편집")
        model.cancelEditing()
    }
}

@MainActor
private func expectMargins(_ model: ItemsModel, width: Double, _ name: String) throws {
    let size = CGSize(width: width, height: 480)
    let view = ItemDetailColumn(model: model, staticRendering: false).background(.token(Tokens.Colors.background))
    let image = try liveRender(view, size: size, scheme: .light, scale: 1)
    let ink = try #require(inkColumns(image, from: Int(Tokens.Space.toolbar)), "\(name): 아무것도 그려지지 않음")
    let margin = Int(Tokens.Space.sectionGap)
    #expect(abs(ink.lowerBound - margin) <= 2, "\(name): 왼쪽 \(ink.lowerBound)")
    #expect(ink.upperBound < Int(width) - margin + 2, "\(name): 오른쪽 \(ink.upperBound) / \(Int(width))")
}

// 바탕과 다른 픽셀이 있는 가장 왼쪽과 오른쪽 열.
private func inkColumns(_ image: NSBitmapImageRep, from top: Int) -> ClosedRange<Int>? {
    guard let data = image.bitmapData else { return nil }
    let pixel = image.bitsPerPixel / 8
    let base = (image.pixelsHigh - 1) * image.bytesPerRow
    func inked(_ x: Int) -> Bool {
        (top..<image.pixelsHigh)
            .contains { y in
                (0..<3).contains { abs(Int(data[y * image.bytesPerRow + x * pixel + $0]) - Int(data[base + $0])) > 6 }
            }
    }
    let columns = 0..<image.pixelsWide
    guard let left = columns.first(where: inked), let right = columns.last(where: inked) else { return nil }
    return left...right
}

@MainActor
@Test func writesStressSnapshots() throws {
    guard let directory = ProcessInfo.processInfo.environment["VAULTUI_SNAPSHOTS"] else { return }
    let folder = URL(fileURLWithPath: directory, isDirectory: true)
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    let normal = CGSize(width: Tokens.Size.windowWidth, height: Tokens.Size.windowHeight)
    let small = CGSize(width: Tokens.Size.windowMinWidth, height: Tokens.Size.windowMinHeight)
    let model = try stressModel()
    func select(_ title: String) { model.selection = model.items.first { $0.title == title }?.id }

    let emptyVault = try stressModel(empty: true)
    try writeLive("stress-empty-vault", size: normal, to: folder) { window(emptyVault) }
    select("ㅇㅇ")
    try writeLive("stress-empty-item", size: normal, to: folder) { window(model) }
    select(longText)
    try writeLive("stress-long", size: normal, to: folder) { window(model) }
    try writeLive("stress-long-scrolled", size: normal, to: folder, scrolled: true) { window(model) }
    try writeLive("stress-long-small", size: small, to: folder) { window(model) }
    model.beginEditing()
    try writeLive("stress-edit", size: normal, to: folder) { window(model) }
    try writeLive("stress-edit-small", size: small, to: folder) { window(model) }
    model.cancelEditing()
    if let password = model.detail?.fields.first(where: { $0.id == "password" }) { model.toggleReveal(password) }
    try writeLive("stress-reveal", size: normal, to: folder) { window(model) }
    model.picked = Set(model.items.map(\.id))
    try writeLive("stress-picked-small", size: small, to: folder) { window(model) }
    model.picked = []
    select("메모")
    try writeLive("stress-note", size: normal, to: folder) { window(model) }
    model.query = "없는 검색어"
    try writeLive("stress-no-results", size: normal, to: folder) { window(model) }
    model.query = ""
    model.filter = .atRisk
    try writeLive("stress-security", size: small, to: folder) { window(model) }
}

@MainActor
@Test func writesStressPanels() throws {
    guard let directory = ProcessInfo.processInfo.environment["VAULTUI_SNAPSHOTS"] else { return }
    let folder = URL(fileURLWithPath: directory, isDirectory: true)
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    let model = try seededModel()
    try writeLive("stress-wifi-import", size: CGSize(width: 440, height: 480), to: folder) {
        MacWiFiImport(model: model, initial: []) {}
    }
    try writeLive("stress-site-rules", size: CGSize(width: 420, height: 420), to: folder) {
        SiteRulesList(rules: [], target: { _ in "" }, forget: { _, _ in })
    }
    try writeLive("stress-devices", size: CGSize(width: 420, height: 200), to: folder) {
        DevicesList(devices: [], working: false) { _ in }
    }
    model.selection = model.items.first { $0.title == "GIST-5G" }?.id
    model.beginEditing()
    let small = CGSize(width: Tokens.Size.windowMinWidth, height: Tokens.Size.windowMinHeight)
    try writeLive("stress-edit-wifi", size: small, to: folder) { window(model) }
}
#endif
