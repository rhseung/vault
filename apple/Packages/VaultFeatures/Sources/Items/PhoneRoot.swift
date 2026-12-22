#if os(iOS)
import SwiftUI
import VaultKit
import VaultUI

// iPhone은 탭, iPad(넓은 화면)는 사이드바, 목록, 상세 세 단이다. 잠겨 있으면 Face ID 화면.
public struct PhoneRoot: View {
    private let model: ItemsModel
    private let session: VaultSession
    @State private var failure: String?
    @Environment(\.scenePhase) private var phase
    @Environment(\.horizontalSizeClass) private var sizeClass

    public init(model: ItemsModel, session: VaultSession) {
        self.model = model
        self.session = session
    }

    private var lock: VaultLock { session.lock }

    public var body: some View {
        Group {
            if lock.isLocked {
                PhoneLockedView(needsAccount: session.needsAccount, unlock: unlock, create: createAccount)
            } else if sizeClass == .regular {
                PadSplitView(model: model, session: session)
            } else {
                PhoneTabs(model: model, session: session)
            }
        }
        .onChange(of: lock.isLocked) { _, locked in
            if locked {
                model.lockDown()
                try? session.engine.lock()
            } else {
                model.reload()
                PhoneWidgetCodes.update(from: model)
            }
        }
        .onChange(of: phase) { _, phase in
            if phase == .active {
                lock.tick()
            } else {
                lock.noteActivity()
            }
        }
        .alert(failure ?? "", isPresented: Binding(get: { failure != nil }, set: { if !$0 { failure = nil } })) {
            Button("확인", role: .cancel) {}
        }
        .task {
            session.prepare()
            if lock.isLocked && !session.needsAccount { unlock() }
            while !Task.isCancelled {
                try? await Task.sleep(for: .seconds(15))
                lock.tick()
            }
        }
    }

    private func unlock() {
        Task { @MainActor in
            do {
                try await session.unlock(reason: "금고 열기")
            } catch {
                failure = PhoneMessages.message(error)
            }
        }
    }

    private func createAccount() {
        Task { @MainActor in
            do {
                try await session.createAccount()
            } catch {
                failure = PhoneMessages.message(error)
            }
        }
    }
}

enum PhoneMessages {
    // 사용자가 취소한 것과 금고가 아직 없는 것은 화면이 이미 말해 주므로 알리지 않는다.
    static func message(_ error: Error) -> String? {
        switch error {
        case VaultSessionError.cancelled, VaultSessionError.noAccount: nil
        case VaultSessionError.noRootKey: "이 기기에 열쇠가 없어요. 복구 키트로 여세요."
        case VaultSessionError.noKeyBundle: "iCloud에서 금고를 찾지 못했어요."
        case KeychainError.status(let code): "키체인 오류 \(code)"
        default: error.localizedDescription
        }
    }
}

struct PhoneLockedView: View {
    let needsAccount: Bool
    let unlock: () -> Void
    let create: () -> Void

    var body: some View {
        VStack(spacing: 18) {
            Spacer()
            VaultLogo()
                .frame(width: 72, height: 72)
            Text(verbatim: "Vault")
                .tokenFont(Tokens.Fonts.title)
                .foregroundStyle(.token(Tokens.Colors.text))
            Spacer()
            if needsAccount {
                Button(action: create) {
                    Text("새 금고 만들기").frame(maxWidth: .infinity)
                }
                .buttonStyle(.capsule(.primary))
                .controlSize(.large)
            } else {
                Button(action: unlock) {
                    Label("Face ID로 열기", systemImage: "faceid").frame(maxWidth: .infinity)
                }
                .buttonStyle(.capsule(.primary))
                .controlSize(.large)
            }
        }
        .padding(.horizontal, Tokens.Space.sectionGap)
        .padding(.bottom, Tokens.Space.sectionGap)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(.token(Tokens.Colors.background))
    }
}

enum PhoneTab: Hashable {
    case items, codes, settings, search
}

struct PhoneTabs: View {
    let model: ItemsModel
    let session: VaultSession
    @State private var tab = PhoneTab.items

    var body: some View {
        TabView(selection: $tab) {
            Tab("항목", systemImage: "square.grid.2x2", value: PhoneTab.items) {
                NavigationStack { PhoneItemList(model: model) }
            }
            Tab("코드", systemImage: "timer", value: PhoneTab.codes) {
                NavigationStack { PhoneCodes(model: model) }
            }
            Tab("설정", systemImage: "gearshape", value: PhoneTab.settings) {
                NavigationStack { PhoneSettings(model: model, lock: session.lock) }
            }
            Tab(value: PhoneTab.search, role: .search) {
                NavigationStack { PhoneSearch(model: model) }
            }
        }
        .tint(.token(Tokens.Colors.accent))
    }
}

struct PadSplitView: View {
    @Bindable var model: ItemsModel
    let session: VaultSession

    var body: some View {
        NavigationSplitView {
            List {
                ForEach(PhoneFilter.all, id: \.title) { entry in
                    Button {
                        model.filter = entry.filter
                    } label: {
                        Label(entry.title, systemImage: entry.systemImage)
                    }
                    .listRowBackground(model.filter == entry.filter ? SwiftUI.Color(Tokens.Colors.accentSoft) : nil)
                }
                Section {
                    Button("지금 잠그기") { session.lockNow() }
                }
            }
            .navigationTitle("Vault")
        } content: {
            ScrollView {
                ListSurface {
                    ForEach(model.items) { item in
                        Button {
                            model.selection = item.id
                        } label: {
                            PhoneItemRow(model: model, item: item, selected: model.selection == item.id)
                        }
                        .buttonStyle(.plain)
                    }
                }
                .padding(Tokens.Space.sectionGap)
            }
            .searchable(text: $model.query, prompt: "검색")
            .navigationTitle(PhoneFilter.title(model.filter))
        } detail: {
            ItemDetailColumn(model: model, staticRendering: false)
        }
        .tint(.token(Tokens.Colors.accent))
    }
}

struct PhoneFilter {
    let title: String
    let systemImage: String
    let filter: ItemFilter

    static let all: [Self] =
        [
            Self(title: "모든 항목", systemImage: "square.grid.2x2", filter: .all),
            Self(title: "즐겨찾기", systemImage: "star", filter: .favorites),
            Self(title: "2단계 인증", systemImage: "checkmark.shield", filter: .twoFactor),
            Self(title: "보안 점검", systemImage: "exclamationmark.triangle", filter: .atRisk),
        ]
        + ItemCategory.allCases.map { Self(title: $0.title, systemImage: $0.systemImage, filter: .category($0)) }
        + [Self(title: "휴지통", systemImage: "trash", filter: .trash)]

    static func title(_ filter: ItemFilter) -> String {
        all.first { $0.filter == filter }?.title ?? "모든 항목"
    }
}
#endif
