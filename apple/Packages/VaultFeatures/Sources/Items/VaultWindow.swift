#if os(macOS)
import SwiftUI
import VaultKit
import VaultUI

public struct VaultWindow: View {
    @Bindable private var model: ItemsModel
    private let staticRendering: Bool
    @AppStorage("sidebarOpen") private var sidebarOpen = true

    // staticRendering은 CI 스냅숏용이다. ImageRenderer가 그리지 못하는 스크롤과 입력란을 평범한 뷰로 바꾼다.
    public init(model: ItemsModel, staticRendering: Bool = false) {
        self.model = model
        self.staticRendering = staticRendering
    }

    public var body: some View {
        GlassWindow(opaque: staticRendering, sidebarOpen: $sidebarOpen) {
            VaultSidebar(model: model)
        } toolbar: {
            if model.filter != .atRisk {
                ItemListToolbar(model: model, staticRendering: staticRendering)
                    .padding(.leading, sidebarOpen ? 0 : Tokens.Size.panelInset)
            }
        } content: {
            if model.filter == .atRisk {
                SecurityView(model: model, staticRendering: staticRendering)
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
            } else {
                HStack(spacing: 0) {
                    ItemListColumn(model: model, staticRendering: staticRendering)
                        .frame(width: ItemListColumn.width)
                    Rectangle()
                        .fill(.token(Tokens.Colors.separator))
                        .frame(width: 1)
                    ItemDetailColumn(model: model, staticRendering: staticRendering)
                        .frame(maxWidth: .infinity, maxHeight: .infinity)
                }
            }
        }
    }
}

struct VaultSidebar: View {
    @Bindable var model: ItemsModel

    var body: some View {
        SidebarColumn {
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
            if !model.vaults.isEmpty {
                SidebarSection("금고")
                vaultRow("개인", systemImage: "person.fill", id: nil)
                ForEach(model.vaults) { vault in
                    vaultRow(vault.name, systemImage: "person.2.fill", id: vault.id)
                }
            }
            SidebarSection("종류")
            ForEach(ItemCategory.allCases, id: \.self) { category in
                row(category.title, systemImage: Self.symbol(category), tint: Self.tint(category), count: nil, filter: .category(category))
            }
            if !model.tags.isEmpty {
                SidebarSection("태그")
                ForEach(model.tags, id: \.self) { tag in
                    row(tag, systemImage: "folder.fill", count: nil, filter: .tag(tag))
                }
            }
            Spacer(minLength: 0)
            row("휴지통", systemImage: "trash.fill", count: model.trashCount == 0 ? nil : model.trashCount, filter: .trash)
                .padding(.bottom, Tokens.Space.listPadding)
        }
    }

    private static func tint(_ category: ItemCategory) -> Token.Color {
        switch category {
        case .login: solid("#4C6EF5")
        case .payment: solid("#F06A28")
        case .identity: solid("#9B5DE5")
        case .developer: solid("#475569")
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
#endif
