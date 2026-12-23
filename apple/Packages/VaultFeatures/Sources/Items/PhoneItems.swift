#if os(iOS)
import SwiftUI
import VaultKit
import VaultUI
import WidgetKit

// iPhone 목록 위의 칩. 사이드바 대신 종류를 고른다.
enum PhoneChip: CaseIterable {
    case all, login, identity, payment, developer

    var title: String {
        switch self {
        case .all: "전체"
        case .login: "로그인"
        case .identity: "신분"
        case .payment: "카드"
        case .developer: "개발"
        }
    }

    var filter: ItemFilter {
        switch self {
        case .all: .all
        case .login: .category(.login)
        case .identity: .category(.identity)
        case .payment: .category(.payment)
        case .developer: .category(.developer)
        }
    }
}

struct PhoneItemList: View {
    @Bindable var model: ItemsModel
    @Binding var path: [String]
    @State private var scanning = false

    var body: some View {
        PaneScroll {
            PhoneItemsContent(model: model)
                .padding(.horizontal, Tokens.Space.sectionGap)
                .padding(.bottom, Tokens.Space.sectionGap)
        }
        .background(.token(Tokens.Colors.background))
        .navigationTitle(model.vault.flatMap { id in model.vaults.first { $0.id == id }?.name } ?? "모든 항목")
        .navigationDestination(for: String.self) { id in
            PhoneDetail(model: model, id: id)
        }
        .toolbar {
            if !model.vaults.isEmpty {
                ToolbarItem(placement: .topBarTrailing) {
                    Menu {
                        Picker("금고", selection: Binding(get: { model.vault }, set: { model.open(vault: $0) })) {
                            Text("개인").tag(String?.none)
                            ForEach(model.vaults) { vault in
                                Text(vault.name).tag(String?.some(vault.id))
                            }
                        }
                    } label: {
                        Image(systemName: "person.2")
                            .accessibilityLabel("금고")
                    }
                }
            }
            ToolbarItem(placement: .topBarLeading) {
                Menu {
                    ForEach(ItemCategory.allCases, id: \.self) { category in
                        Button(category.title, systemImage: category.systemImage) {
                            model.create(type: category.types.first ?? "login", title: "")
                            showDraft()
                        }
                    }
                } label: {
                    Image(systemName: "plus")
                        .accessibilityLabel("새 항목")
                }
            }
            ToolbarItem(placement: .topBarLeading) {
                Button {
                    scanning = true
                } label: {
                    Image(systemName: "camera")
                        .accessibilityLabel("찍어서 추가")
                }
            }
        }
        .fullScreenCover(isPresented: $scanning) {
            PhoneScanSheet(model: model)
        }
        .onAppear(perform: showDraft)
    }

    private func showDraft() {
        if model.isEditing, let id = model.selection { path = [id] }
    }
}

struct PhoneItemsContent: View {
    let model: ItemsModel
    var staticRendering = false

    var body: some View {
        VStack(alignment: .leading, spacing: Tokens.Space.sectionGap) {
            chips
            if model.filter == .all && !model.favoriteItems.isEmpty {
                section("즐겨찾기", items: model.favoriteItems)
                section("항목", items: model.items.filter { !$0.favorite })
            } else {
                section(nil, items: model.items)
            }
        }
    }

    private var chips: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: Tokens.Space.groupGap) {
                ForEach(PhoneChip.allCases, id: \.self) { chip in
                    let selected = model.filter == chip.filter
                    Button(chip.title) { model.filter = chip.filter }
                        .buttonStyle(.capsule(selected ? .primary : .secondary))
                }
            }
        }
        .scrollDisabled(staticRendering)
    }

    @ViewBuilder
    private func section(_ title: String?, items: [ItemSummary]) -> some View {
        if !items.isEmpty {
            VStack(alignment: .leading, spacing: Tokens.Space.groupGap) {
                if let title {
                    Text(title)
                        .tokenFont(Tokens.Fonts.group)
                        .foregroundStyle(.token(Tokens.Colors.textSecondary))
                        .padding(.horizontal, Tokens.Space.grid)
                }
                ListSurface {
                    ForEach(items) { item in
                        if staticRendering {
                            // 스냅숏에는 NavigationStack이 없어 링크가 꺼진 색으로 그려진다.
                            PhoneItemRow(model: model, item: item, selected: false, staticRendering: true)
                        } else {
                            NavigationLink(value: item.id) {
                                PhoneItemRow(model: model, item: item, selected: false)
                            }
                            .buttonStyle(.plain)
                        }
                    }
                }
            }
        }
    }
}

struct PhoneItemRow: View {
    let model: ItemsModel
    let item: ItemSummary
    let selected: Bool
    var staticRendering = false

    var body: some View {
        ListRow(item.title.isEmpty ? "제목 없음" : item.title, subtitle: item.subtitle, selected: selected) {
            ItemIcon(type: item.type, title: item.title, color: item.color, site: item.site, icon: item.icon)
        } trailing: {
            if item.twoFactor {
                if staticRendering {
                    code
                } else {
                    TimelineView(.periodic(from: .now, by: 1)) { _ in code }
                }
            }
        }
        .contentShape(Rectangle())
    }

    @ViewBuilder private var code: some View {
        if let code = model.oneTimeCode(for: item.id) {
            HStack(spacing: Tokens.Space.groupGap) {
                Text(OneTimeCodeFormat.grouped(code.code))
                    .tokenFont(Tokens.Fonts.bodyStrong)
                    .monospacedDigit()
                    .foregroundStyle(.token(Tokens.Colors.text))
                CountdownRing(remaining: code.remainingSeconds, period: code.period, size: 14)
            }
        }
    }
}

struct PhoneDetail: View {
    let model: ItemsModel
    let id: String
    @State private var scanningCodes = false
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        ItemDetailColumn(model: model, staticRendering: false)
            .background(.token(Tokens.Colors.background))
            .navigationBarTitleDisplayMode(.inline)
            .navigationBarBackButtonHidden(model.isEditing)
            .toolbar(model.isEditing ? .hidden : .automatic, for: .tabBar)
            .onAppear { model.selection = id }
            .onChange(of: model.selection) { if model.selection != id && model.summaries[id] == nil { dismiss() } }
            .toolbar {
                if model.detail?.type == "login" {
                    ToolbarItem(placement: .topBarTrailing) {
                        Menu {
                            Button("복구 코드 찍기", systemImage: "camera") { scanningCodes = true }
                        } label: {
                            Image(systemName: "ellipsis")
                                .accessibilityLabel("더 보기")
                        }
                    }
                }
            }
            .fullScreenCover(isPresented: $scanningCodes) {
                PhoneRecoveryScanSheet(model: model, id: id)
            }
    }
}

struct PhoneCodes: View {
    let model: ItemsModel
    @State private var query = ""

    private var items: [ItemSummary] {
        model.twoFactorItems.filter {
            query.isEmpty || $0.title.localizedCaseInsensitiveContains(query) || ($0.subtitle ?? "").localizedCaseInsensitiveContains(query)
        }
    }

    var body: some View {
        PaneScroll {
            TimelineView(.periodic(from: .now, by: 1)) { _ in
                PhoneCodesContent(model: model, items: items)
            }
            .padding(Tokens.Space.sectionGap)
        }
        .background(.token(Tokens.Colors.background))
        .searchable(text: $query, prompt: "검색")
        .navigationTitle("코드")
    }
}

struct PhoneCodesContent: View {
    let model: ItemsModel
    let items: [ItemSummary]

    var body: some View {
        ListSurface {
            ForEach(items) { item in
                Button {
                    model.copyOneTimeCode(for: item.id)
                } label: {
                    PhoneCodeRow(item: item, code: model.oneTimeCode(for: item.id))
                }
                .buttonStyle(.plain)
            }
        }
    }
}

struct PhoneCodeRow: View {
    let item: ItemSummary
    let code: OneTimeCode?

    var body: some View {
        ListRow(item.title, subtitle: item.subtitle) {
            ItemIcon(type: item.type, title: item.title, color: item.color, site: item.site, icon: item.icon)
        } trailing: {
            if let code {
                HStack(spacing: Tokens.Space.groupGap) {
                    Text(OneTimeCodeFormat.grouped(code.code))
                        .font(.system(size: 22, weight: .semibold).monospacedDigit())
                        .foregroundStyle(.token(Tokens.Colors.text))
                    CountdownRing(remaining: code.remainingSeconds, period: code.period, size: 16)
                }
            }
        }
        .contentShape(Rectangle())
    }
}

struct PhoneSearch: View {
    @Bindable var model: ItemsModel

    var body: some View {
        PaneScroll {
            ListSurface {
                ForEach(model.items) { item in
                    NavigationLink(value: item.id) {
                        PhoneItemRow(model: model, item: item, selected: false)
                    }
                    .buttonStyle(.plain)
                }
            }
            .padding(Tokens.Space.sectionGap)
        }
        .background(.token(Tokens.Colors.background))
        .searchable(text: $model.query, prompt: "검색")
        .navigationTitle("검색")
        .navigationDestination(for: String.self) { id in
            PhoneDetail(model: model, id: id)
        }
    }
}

// 기능 폴더끼리 import하지 않으므로, 공유 금고 화면은 앱이 환경으로 넣어 준다.
public struct SettingsDestination: Sendable {
    public let title: String
    public let make: @MainActor @Sendable () -> AnyView

    public init(title: String, make: @escaping @MainActor @Sendable () -> AnyView) {
        self.title = title
        self.make = make
    }
}

extension EnvironmentValues {
    @Entry public var sharingSettings: SettingsDestination?
}

struct PhoneSettings: View {
    let model: ItemsModel
    let lock: VaultLock
    @AppStorage(PhoneWidgetCodes.enabledKey) private var widgetCodes = false
    @Environment(\.sharingSettings) private var sharing
    @AppStorage(PhoneWatchSettings.enabledKey) private var watchFavorites = false

    private static let choices: [(String, TimeInterval)] = [
        ("1분", 60), ("5분", 300), ("15분", 900), ("1시간", 3600),
    ]

    var body: some View {
        PaneScroll {
            VStack(spacing: Tokens.Space.sectionGap) {
                FieldGroup("잠금") {
                    FieldRow("자동 잠금") {
                        Picker("자동 잠금", selection: Binding(get: { lock.autoLockAfter }, set: { lock.autoLockAfter = $0 })) {
                            ForEach(Self.choices, id: \.1) { Text($0.0).tag($0.1) }
                        }
                        .labelsHidden()
                    }
                }
                FieldGroup("위젯") {
                    FieldRow("즐겨찾기 인증 코드") {
                        Toggle("즐겨찾기 인증 코드", isOn: $widgetCodes)
                            .labelsHidden()
                            .toggleStyle(.switch)
                            .tint(.token(Tokens.Colors.accent))
                    }
                }
                .onChange(of: widgetCodes) { _, _ in PhoneWidgetCodes.update(from: model) }
                if let sharing {
                    FieldGroup {
                        NavigationLink {
                            sharing.make()
                        } label: {
                            FieldRow(sharing.title) {
                                Text("가족과 팀")
                            }
                        }
                        .buttonStyle(.plain)
                    }
                }
                FieldGroup("Apple Watch") {
                    FieldRow("즐겨찾기 보내기") {
                        Toggle("즐겨찾기 보내기", isOn: $watchFavorites)
                            .labelsHidden()
                            .toggleStyle(.switch)
                            .tint(.token(Tokens.Colors.accent))
                    }
                }
                Button("지금 잠그기") { lock.lock() }
                    .buttonStyle(.capsule(.destructive))
            }
            .padding(Tokens.Space.sectionGap)
        }
        .background(.token(Tokens.Colors.background))
        .navigationTitle("설정")
    }
}

public enum PhoneWatchSettings {
    public static let enabledKey = "watchFavorites"
}

// 켜 두면 금고를 열 때마다 즐겨찾기 2FA 링크를 위젯이 읽는 기기 키체인에 맞춰 둔다. 끄면 바로 지운다.
public enum PhoneWidgetCodes {
    public static let enabledKey = "widgetCodes"

    @MainActor
    public static func update(from model: ItemsModel) {
        if UserDefaults.standard.bool(forKey: enabledKey) {
            try? WidgetCodeStore().save(model.favoriteCodes())
        } else {
            WidgetCodeStore().clear()
        }
        WidgetCenter.shared.reloadAllTimelines()
    }
}
#endif
