#if os(macOS)
import AppKit
import AuthenticationServices
import SwiftUI
import UniformTypeIdentifiers
import VaultKit
import VaultUI

// 잠겨 있으면 잠금 화면, 열려 있으면 본체 창.
public struct VaultRoot: View {
    private let model: ItemsModel
    private let session: VaultSession
    @State private var password = ""
    @State private var failure: String?
    @State private var recovery: RecoveryRequest?
    @State private var choosingBackup = false
    @State private var exchange: UUID?

    public init(model: ItemsModel, session: VaultSession) {
        self.model = model
        self.session = session
    }

    private var lock: VaultLock { session.lock }

    public var body: some View {
        Group {
            if lock.isLocked {
                LockedView(password: $password, unlock: unlock) {
                    if session.needsAccount {
                        Button("새 금고 만들기") { createAccount() }
                        Button("백업에서 복원") { choosingBackup = true }
                    } else if session.needsRecovery {
                        Button("복구 키로 열기") { recovery = .slot }
                    } else {
                        Button {
                            unlockWithWatch()
                        } label: {
                            Label("Apple Watch로 열기", systemImage: "applewatch")
                        }
                    }
                }
            } else {
                VaultWindow(model: model)
            }
        }
        .environment(\.siteIcons, .live)
        .frame(minWidth: Tokens.Size.windowMinWidth, minHeight: Tokens.Size.windowMinHeight)
        .onChange(of: lock.isLocked) { _, locked in
            if locked {
                model.lockDown()
                try? session.engine.lock()
            } else {
                model.reload()
                receiveExchange()
            }
        }
        // 다른 앱이 Vault를 골라 내보내면 시스템이 이 활동으로 연다. 잠겨 있으면 연 뒤에 받는다.
        .onContinueUserActivity(CredentialExchange.activityType) { activity in
            exchange = activity.userInfo?[ASCredentialImportToken] as? UUID
            receiveExchange()
        }
        .alert(failure ?? "", isPresented: Binding(get: { failure != nil }, set: { if !$0 { failure = nil } })) {
            Button("확인", role: .cancel) {}
        }
        .fileImporter(isPresented: $choosingBackup, allowedContentTypes: [Self.backupType]) { result in
            guard case .success(let url) = result else { return }
            openBackup(url)
        }
        .sheet(item: $recovery) { request in
            RecoveryKeySheet(title: request.title) { key in
                try await recover(request, key: key)
            }
        }
        .task {
            session.prepare()
        }
    }

    private func receiveExchange() {
        guard let token = exchange, !lock.isLocked else { return }
        exchange = nil
        Task { await model.receiveExchange(token: token) }
    }

    // 암호 칸은 기기 암호를 받는 시스템 창으로 이어진다. 입력한 글자는 쓰지 않고 지운다.
    private func unlock() {
        password = ""
        Task { @MainActor in
            do {
                try await session.unlock(reason: "금고 열기")
            } catch {
                failure = Self.message(error)
            }
        }
    }

    // 맥의 사본은 userPresence로 감싸 Touch ID, Apple Watch, 기기 암호 중 무엇으로든 열린다.
    private func unlockWithWatch() {
        unlock()
    }

    private static let backupType = UTType(filenameExtension: BackupWriter.fileExtension) ?? .data

    private func openBackup(_ url: URL) {
        let scoped = url.startAccessingSecurityScopedResource()
        defer { if scoped { url.stopAccessingSecurityScopedResource() } }
        do {
            let bytes = try Data(contentsOf: url)
            if try Recovery.backupHasSlot(bytes) {
                recovery = .backup(bytes)
            } else {
                Task { @MainActor in
                    do {
                        try await session.restore(backup: bytes, recoveryKey: nil)
                    } catch {
                        failure = Self.message(error)
                    }
                }
            }
        } catch {
            failure = Self.message(error)
        }
    }

    private func recover(_ request: RecoveryRequest, key: String) async throws {
        switch request {
        case .slot: try await session.recover(key: key)
        case .backup(let bytes): try await session.restore(backup: bytes, recoveryKey: key)
        }
    }

    private func createAccount() {
        Task { @MainActor in
            do {
                try await session.createAccount()
            } catch {
                failure = Self.message(error)
            }
        }
    }

    // 사용자가 취소한 것과 금고가 아직 없는 것은 화면이 이미 말해 주므로 알리지 않는다.
    private static func message(_ error: Error) -> String? {
        switch error {
        case VaultSessionError.cancelled, VaultSessionError.noAccount: nil
        case VaultSessionError.noRootKey: "이 기기에 열쇠가 없어요. 복구 키트로 여세요."
        case VaultSessionError.noKeyBundle: "iCloud에서 금고를 찾지 못했어요."
        case VaultSessionError.noRecoverySlot: "iCloud에 복구 키트 기록이 없어요. 백업 파일로 복원하세요."
        case KeychainError.status(let code): "키체인 오류 \(code)"
        default: error.localizedDescription
        }
    }
}

enum RecoveryRequest: Identifiable {
    case slot
    case backup(Data)

    var id: String {
        switch self {
        case .slot: "slot"
        case .backup: "backup"
        }
    }

    var title: String {
        switch self {
        case .slot: "복구 키로 열기"
        case .backup: "백업에서 복원"
        }
    }
}

struct RecoveryKeySheet: View {
    let title: String
    let submit: (String) async throws -> Void
    var staticKey: String?
    @State private var key = ""
    @State private var working = false
    @State private var failed = false
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        VStack(alignment: .leading, spacing: Tokens.Space.grid * 4) {
            Text(title)
                .tokenFont(Tokens.Fonts.bodyStrong)
                .foregroundStyle(.token(Tokens.Colors.text))
            if let staticKey {
                Text(staticKey)
                    .tokenFont(Tokens.Fonts.body)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.horizontal, Tokens.Space.grid * 2)
                    .padding(.vertical, Tokens.Space.grid)
                    .background(.token(Tokens.Colors.card), in: RoundedRectangle(cornerRadius: 6))
                    .overlay(RoundedRectangle(cornerRadius: 6).strokeBorder(.token(Tokens.Colors.outline)))
            } else {
                TextField("복구 키", text: $key)
                    .textFieldStyle(.roundedBorder)
                    .autocorrectionDisabled()
                    .onSubmit(open)
            }
            if failed {
                Text("복구 키가 맞지 않아요")
                    .tokenFont(Tokens.Fonts.secondary)
                    .foregroundStyle(.token(Tokens.Colors.danger))
            }
            HStack {
                Spacer()
                Button("취소") { dismiss() }
                    .buttonStyle(.capsule(.plain))
                    .keyboardShortcut(.cancelAction)
                Button("열기", action: open)
                    .buttonStyle(.capsule(.primary))
                    .keyboardShortcut(.defaultAction)
                    .disabled(!Recovery.isValid(staticKey ?? key) || working)
            }
        }
        .padding(Tokens.Space.grid * 5)
        .frame(width: 420)
    }

    private func open() {
        guard Recovery.isValid(key), !working else { return }
        Task { @MainActor in
            working = true
            defer { working = false }
            do {
                try await submit(key)
                key = ""
                dismiss()
            } catch {
                failed = true
            }
        }
    }
}

// 메뉴 막대 보조 입구. 검색해서 누르면 본체 창에서 그 항목을 연다.
public struct VaultMenuBarContent: View {
    @Bindable private var model: ItemsModel
    private let lock: VaultLock
    @Environment(\.openWindow) private var openWindow

    public init(model: ItemsModel, lock: VaultLock) {
        self.model = model
        self.lock = lock
    }

    public var body: some View {
        VStack(alignment: .leading, spacing: Tokens.Space.grid * 2) {
            if lock.isLocked {
                Button {
                    open()
                } label: {
                    Label("금고 열기", systemImage: "lock.open")
                }
                .buttonStyle(.capsule(.primary))
            } else {
                HStack(spacing: Tokens.Space.grid * 2) {
                    TextField("검색", text: $model.query)
                        .textFieldStyle(.roundedBorder)
                    Button {
                        model.findCodesOnScreen()
                    } label: {
                        Image(systemName: "qrcode.viewfinder")
                            .accessibilityLabel("화면에서 QR 찾기")
                    }
                    .buttonStyle(.icon)
                    Button {
                        lock.lock()
                    } label: {
                        Image(systemName: "lock")
                            .accessibilityLabel("지금 잠그기")
                    }
                    .buttonStyle(.icon)
                }
                ForEach(model.items.prefix(8)) { item in
                    Button {
                        model.selection = item.id
                        open()
                    } label: {
                        ListRow(item.title, subtitle: item.subtitle) {
                            ItemIcon(type: item.type, title: item.title, color: item.color, site: item.site, icon: item.icon)
                        }
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                }
            }
        }
        .padding(Tokens.Space.grid * 3)
        .frame(width: 300)
        .environment(\.siteIcons, .live)
    }

    private func open() {
        openWindow(id: "main")
        NSApp.activate()
    }
}

public struct VaultSettings: View {
    @AppStorage("showsMenuBarExtra") private var showsMenuBarExtra = true
    @AppStorage(ReminderScheduler.leadDaysKey) private var expiryLeadDays = 30
    @AppStorage(Clipboard.clearAfterKey) private var clipboardSeconds = 90
    @Bindable private var lock: VaultLock

    public init(lock: VaultLock) {
        self.lock = lock
    }

    public var body: some View {
        Form {
            Toggle("메뉴 막대에 표시", isOn: $showsMenuBarExtra)
            Picker("자동 잠금", selection: $lock.autoLockAfter) {
                Text("1분").tag(TimeInterval(60))
                Text("5분").tag(TimeInterval(5 * 60))
                Text("10분").tag(TimeInterval(10 * 60))
                Text("1시간").tag(TimeInterval(60 * 60))
                Text("안 함").tag(TimeInterval(0))
            }
            Toggle("잠자기 때 잠그기", isOn: $lock.lockOnSleep)
            Toggle("화면 잠금 때 잠그기", isOn: $lock.lockOnScreenLock)
            Picker("만료 알림", selection: $expiryLeadDays) {
                Text("30일 전").tag(30)
                Text("7일 전").tag(7)
                Text("하루 전").tag(1)
                Text("당일만").tag(0)
                Text("안 함").tag(-1)
            }
            Picker("복사한 비밀번호 지우기", selection: $clipboardSeconds) {
                Text("30초 뒤").tag(30)
                Text("90초 뒤").tag(90)
                Text("3분 뒤").tag(180)
                Text("10분 뒤").tag(600)
                Text("안 함").tag(0)
            }
        }
        .formStyle(.grouped)
        .frame(width: 380)
    }
}
#endif
