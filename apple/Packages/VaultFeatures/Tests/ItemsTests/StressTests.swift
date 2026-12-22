#if os(macOS)
import Foundation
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
    try writeLive("stress-long-small", size: small, to: folder) { window(model) }
    model.beginEditing()
    try writeLive("stress-edit", size: normal, to: folder) { window(model) }
    try writeLive("stress-edit-small", size: small, to: folder) { window(model) }
    model.cancelEditing()
    if let password = model.detail?.fields.first(where: { $0.id == "password" }) { model.toggleReveal(password) }
    try writeLive("stress-reveal", size: normal, to: folder) { window(model) }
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
