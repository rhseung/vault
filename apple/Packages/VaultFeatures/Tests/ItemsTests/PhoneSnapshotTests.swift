#if os(iOS)
import SwiftUI
import Testing
import UIKit
import VaultUI

@testable import Items

// PR 본문에 붙일 iPhone 화면을 iOS 시뮬레이터에서 뽑는다. 시스템 막대(탭, 내비게이션)는 ImageRenderer가 그리지 않아 본문만 담는다.
@MainActor
@Test func writesPhoneSnapshots() throws {
    guard let directory = ProcessInfo.processInfo.environment["VAULTUI_SNAPSHOTS"] else { return }
    let folder = URL(fileURLWithPath: directory, isDirectory: true)
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    let model = try seededModel()
    model.filter = .all
    try write("ios-items", to: folder) {
        PhoneScreen(title: "모든 항목") { PhoneItemsContent(model: model, staticRendering: true) }
    }
    try write("ios-codes", to: folder) {
        PhoneScreen(title: "코드") { PhoneCodesContent(model: model, items: model.twoFactorItems) }
    }
    model.selection = model.items.first { $0.title == "GitHub" }?.id
    try write("ios-detail", to: folder) {
        ItemDetailColumn(model: model, staticRendering: true)
            .padding(.top, 54)
            .frame(width: 393, height: 852, alignment: .top)
            .background(.token(Tokens.Colors.background))
    }
    let scanned = try #require(
        model.readScannedText(["SAMPLE BANK", "4242 4242 4242 4242", "VALID THRU 04/28", "HONG GILDONG"], kind: .card)
    )
    try write("ios-scan-review", to: folder) {
        ScanReviewView(draft: scanned, staticRendering: true, save: { _ in }, retake: {})
            .padding(.top, 54)
            .frame(width: 393, height: 852, alignment: .top)
            .background(.token(Tokens.Colors.background))
    }
    try write("ipad-split", to: folder) {
        HStack(spacing: 0) {
            PadSidebar(model: model, open: { _ in }, lock: {})
                .padding(.top, 24)
                .frame(maxHeight: .infinity, alignment: .top)
            Divider()
            PadItemList(model: model)
                .frame(width: 360)
                .frame(maxHeight: .infinity, alignment: .top)
            Divider()
            ItemDetailColumn(model: model, staticRendering: true)
        }
        .frame(width: 1180, height: 820)
        .background(.token(Tokens.Colors.background))
    }
    try write("ios-locked", to: folder) {
        PhoneLockedView(needsAccount: false, unlock: {}, create: {})
            .frame(width: 393, height: 852)
    }
}

private struct PhoneScreen<Content: View>: View {
    let title: String
    @ViewBuilder let content: Content

    var body: some View {
        VStack(alignment: .leading, spacing: Tokens.Space.sectionGap) {
            Text(title)
                .font(.largeTitle.bold())
                .foregroundStyle(.token(Tokens.Colors.text))
            content
            Spacer(minLength: 0)
        }
        .padding(.horizontal, Tokens.Space.sectionGap)
        .padding(.top, 64)
        .frame(width: 393, height: 852, alignment: .top)
        .background(.token(Tokens.Colors.background))
    }
}

@MainActor
private func write(_ scene: String, to folder: URL, @ViewBuilder content: () -> some View) throws {
    let view = content()
    for scheme in [ColorScheme.light, .dark] {
        let name = scheme == .dark ? "dark" : "light"
        let renderer = ImageRenderer(content: view.environment(\.colorScheme, scheme))
        renderer.scale = 2
        let png = try #require(renderer.uiImage?.pngData())
        try png.write(to: folder.appendingPathComponent("\(scene)-\(name).png"))
    }
}
#endif
