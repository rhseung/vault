#if os(macOS)
import SwiftUI
import UniformTypeIdentifiers
import VaultKit
import VaultUI

public struct BackupSettings: View {
    @Bindable private var schedule: BackupSchedule
    private let session: VaultSession
    @State private var hasKit: Bool
    @State private var choosingFolder = false
    @State private var confirmingNewKit = false
    @State private var working = false
    @State private var failure: String?

    public init(schedule: BackupSchedule, session: VaultSession) {
        self.schedule = schedule
        self.session = session
        _hasKit = State(initialValue: session.hasRecoveryKit)
    }

    public var body: some View {
        BackupSettingsForm(
            hasKit: hasKit,
            folder: schedule.folder,
            interval: $schedule.interval,
            lastBackup: schedule.lastBackup,
            failed: schedule.failed,
            working: working,
            makeKit: { if hasKit { confirmingNewKit = true } else { makeKit() } },
            chooseFolder: { choosingFolder = true },
            backUpNow: backUpNow
        )
        .fileImporter(isPresented: $choosingFolder, allowedContentTypes: [.folder]) { result in
            guard case .success(let url) = result else { return }
            do {
                try schedule.choose(folder: url)
            } catch {
                failure = error.localizedDescription
            }
        }
        .confirmationDialog("복구 키트를 새로 만들까요?", isPresented: $confirmingNewKit) {
            Button("새로 만들기", role: .destructive) { makeKit() }
        } message: {
            Text("이전에 인쇄한 키트로는 더 이상 열 수 없습니다.")
        }
        .alert(failure ?? "", isPresented: Binding(get: { failure != nil }, set: { if !$0 { failure = nil } })) {
            Button("확인", role: .cancel) {}
        }
    }

    // 키트를 저장하기 전에 슬롯이 바뀌므로, 저장 창을 닫아도 새 키트만 유효하다. 그래서 취소하면 다시 만들라고 남겨 둔다.
    private func makeKit() {
        Task { @MainActor in
            working = true
            defer { working = false }
            do {
                let page = try await session.makeRecoveryKit()
                hasKit = true
                let panel = NSSavePanel()
                panel.nameFieldStringValue = "Vault 복구 키트.pdf"
                panel.allowedContentTypes = [.pdf]
                guard panel.runModal() == .OK, let url = panel.url else { return }
                try page.pdf().write(to: url, options: .atomic)
                NSWorkspace.shared.open(url)
            } catch {
                failure = error.localizedDescription
            }
        }
    }

    private func backUpNow() {
        Task { @MainActor in
            working = true
            defer { working = false }
            do {
                let url = try await schedule.backUp(session: session)
                NSWorkspace.shared.activateFileViewerSelecting([url])
            } catch {
                failure = error.localizedDescription
            }
        }
    }
}

struct BackupSettingsForm: View {
    let hasKit: Bool
    let folder: URL?
    @Binding var interval: BackupSchedule.Interval
    let lastBackup: Date?
    let failed: Bool
    let working: Bool
    let makeKit: () -> Void
    let chooseFolder: () -> Void
    let backUpNow: () -> Void
    var staticRendering = false

    var body: some View {
        VStack(alignment: .leading, spacing: Tokens.Space.sectionGap) {
            FieldGroup {
                FieldRow("복구 키트", text: hasKit ? "만들어 둠" : "없음") {
                    Button(hasKit ? "다시 만들기" : "만들기", action: makeKit)
                        .buttonStyle(.capsule(hasKit ? .plain : .primary))
                        .disabled(working)
                }
            }
            FieldGroup("정기 백업") {
                FieldRow("폴더", text: folder?.lastPathComponent ?? "없음") {
                    Button(folder == nil ? "고르기" : "바꾸기", action: chooseFolder)
                        .buttonStyle(.capsule(folder == nil ? .primary : .plain))
                }
                FieldRow("주기", text: Self.title(interval)) {
                    if !staticRendering {
                        Menu {
                            Picker("주기", selection: $interval) {
                                ForEach(BackupSchedule.Interval.allCases, id: \.self) { option in
                                    Text(Self.title(option)).tag(option)
                                }
                            }
                            .pickerStyle(.inline)
                        } label: {
                            Image(systemName: "chevron.up.chevron.down")
                        }
                        .menuIndicator(.hidden)
                        .buttonStyle(.icon)
                        .accessibilityLabel("주기 바꾸기")
                        .disabled(folder == nil)
                    }
                }
                FieldRow("마지막 백업") {
                    HStack(spacing: Tokens.Space.grid) {
                        if failed {
                            Image(systemName: "exclamationmark.triangle.fill")
                                .foregroundStyle(.token(Tokens.Colors.warning))
                                .accessibilityLabel("실패")
                        }
                        if let lastBackup {
                            Text(lastBackup, format: .dateTime.year().month().day().hour().minute())
                                .monospacedDigit()
                        } else {
                            Text("없음")
                        }
                    }
                } actions: {
                    Button("지금 백업", action: backUpNow)
                        .buttonStyle(.capsule(.plain))
                        .disabled(folder == nil || working)
                }
            }
        }
        .padding(Tokens.Space.sectionGap)
        .frame(width: 420, alignment: .top)
        .background(.token(Tokens.Colors.background))
    }

    static func title(_ interval: BackupSchedule.Interval) -> String {
        switch interval {
        case .daily: "매일"
        case .weekly: "매주"
        case .monthly: "매월"
        case .off: "안 함"
        }
    }
}
#endif
