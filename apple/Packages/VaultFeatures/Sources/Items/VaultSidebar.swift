import SwiftUI
import VaultUI

struct VaultSidebar: View {
    @Bindable var model: ItemsModel
    @AppStorage("hiddenCategories") private var hiddenCategories = ""

    private var hidden: Set<String> {
        Set(hiddenCategories.split(separator: ",").map(String.init))
    }

    private func setHidden(_ category: ItemCategory, _ hide: Bool) {
        var next = hidden
        if hide { next.insert(category.rawValue) } else { next.remove(category.rawValue) }
        hiddenCategories = next.sorted().joined(separator: ",")
    }

    var body: some View {
        SidebarColumn {
            cards
            // 태그와 금고가 많으면 휴지통이 창 밖으로 밀리므로 넘칠 때만 스크롤한다.
            ViewThatFits(in: .vertical) {
                sections
                PaneScroll { sections.padding(.bottom, Self.fade) }
                    .mask { fadedEdges }
            }
            .frame(maxHeight: .infinity, alignment: .top)
            if model.archiveCount > 0 || model.filter == .archive {
                row("보관함", systemImage: "archivebox.fill", count: model.archiveCount, filter: .archive)
            }
            row("휴지통", systemImage: "trash.fill", count: model.trashCount == 0 ? nil : model.trashCount, filter: .trash)
                .padding(.bottom, Tokens.Space.listPadding)
        }
    }

    // 고정된 카드와 휴지통 옆에서 줄이 칼같이 잘리지 않게 위아래 끝을 흐린다. 위쪽 너비는 섹션 제목의 윗여백과 같다.
    private static let fade = 12.0

    private var fadedEdges: some View {
        VStack(spacing: 0) {
            LinearGradient(colors: [.clear, .black], startPoint: .top, endPoint: .bottom)
                .frame(height: Self.fade)
            Color.black
            LinearGradient(colors: [.black, .clear], startPoint: .top, endPoint: .bottom)
                .frame(height: Self.fade)
        }
    }

    private var cards: some View {
        Grid(horizontalSpacing: Tokens.Size.panelInset, verticalSpacing: Tokens.Size.panelInset) {
            GridRow {
                card("모든 항목", systemImage: "square.grid.2x2.fill", tint: "#1F8A6B", count: model.allCount, filter: .all)
                card("즐겨찾기", systemImage: "star.fill", tint: "#F2A516", count: model.favoriteCount, filter: .favorites)
            }
            GridRow {
                card("2단계 인증", systemImage: "checkmark.shield.fill", tint: "#2F7BEF", count: model.twoFactorCount, filter: .twoFactor)
                card("보안 점검", systemImage: "shield.fill", tint: "#E5484D", count: model.atRiskCount, filter: .atRisk)
            }
        }
    }

    private var sections: some View {
        VStack(alignment: .leading, spacing: 2) {
            if !model.vaults.isEmpty {
                SidebarSection("금고")
                vaultRow("개인", systemImage: "person.fill", id: nil)
                    .dropDestination(for: String.self) { ids, _ in
                        Task { await model.move(ids, to: nil) }
                        return true
                    }
                ForEach(model.vaults) { vault in
                    vaultRow(vault.name, systemImage: "person.2.fill", id: vault.id)
                        .dropDestination(for: String.self) { ids, _ in
                            Task { await model.move(ids, to: vault.id) }
                            return true
                        }
                }
            }
            SidebarSection("종류")
                .contextMenu { categoryMenu }
            ForEach(ItemCategory.allCases.filter { !hidden.contains($0.rawValue) }, id: \.self) { category in
                row(category.title, systemImage: Self.symbol(category), tint: Self.tint(category), count: nil, filter: .category(category))
                    .contextMenu {
                        Button("사이드바에서 숨기기") { setHidden(category, true) }
                        Divider()
                        categoryMenu
                    }
            }
            if !model.tags.isEmpty {
                SidebarSection("태그")
                ForEach(model.tags, id: \.self) { tag in
                    row(tag, systemImage: "folder.fill", count: nil, filter: .tag(tag))
                        .dropDestination(for: String.self) { ids, _ in
                            model.addTag(tag, to: ids)
                        }
                }
            }
        }
    }

    // 숨긴 종류를 체크박스처럼 다시 켠다.
    @ViewBuilder
    private var categoryMenu: some View {
        ForEach(ItemCategory.allCases, id: \.self) { category in
            Toggle(
                category.title,
                isOn: Binding(get: { !hidden.contains(category.rawValue) }, set: { setHidden(category, !$0) })
            )
        }
    }

    private static func tint(_ category: ItemCategory) -> Token.Color {
        switch category {
        case .login: solid("#4C6EF5")
        case .payment: solid("#F06A28")
        case .identity: solid("#9B5DE5")
        case .developer: Token.Color(light: "#475569", dark: "#94A3B8")
        case .wifi: solid("#12A4D9")
        case .note: solid("#B7852B")
        }
    }

    private static func symbol(_ category: ItemCategory) -> String {
        switch category {
        case .login: "key.horizontal.fill"
        case .payment: "creditcard.fill"
        case .identity: "person.text.rectangle.fill"
        case .developer: "curlybraces.square.fill"
        case .wifi: "wifi"
        case .note: "doc.text.fill"
        }
    }

    private static func solid(_ hex: String) -> Token.Color {
        Token.Color(light: hex, dark: hex)
    }

    private func card(_ title: String, systemImage: String, tint: String, count: Int, filter: ItemFilter) -> some View {
        Button {
            model.filter = filter
        } label: {
            SidebarCard(title, systemImage: systemImage, tint: Self.solid(tint), count: count, selected: model.filter == filter)
        }
        .buttonStyle(.plain)
    }

    private func vaultRow(_ title: String, systemImage: String, id: String?) -> some View {
        Button {
            model.open(vault: id)
        } label: {
            SidebarRow(title, systemImage: systemImage, tint: Self.solid("#1F8A6B"), count: nil, selected: model.vault == id)
        }
        .buttonStyle(.plain)
    }

    private func row(
        _ title: String,
        systemImage: String,
        tint: Token.Color = SidebarRow.fallbackTint,
        count: Int?,
        filter: ItemFilter
    ) -> some View {
        Button {
            model.filter = filter
        } label: {
            SidebarRow(title, systemImage: systemImage, tint: tint, count: count, selected: model.filter == filter)
        }
        .buttonStyle(.plain)
    }
}
