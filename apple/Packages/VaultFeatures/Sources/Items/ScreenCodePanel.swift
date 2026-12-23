#if os(macOS)
import SwiftUI
import VaultKit
import VaultUI

struct ScreenCodePanel: View {
    static let panelID = "screen-code"

    @Bindable var model: ScreenCodeModel
    var staticRendering = false

    var body: some View {
        switch model.phase {
        case .scanning:
            PanelCard("화면에서 QR 찾는 중", primary: PanelAction("닫기") { model.close() })
        case .denied:
            PanelCard(
                "화면 기록 권한 필요",
                primary: PanelAction("설정 열기") { model.openSettings() },
                secondary: PanelAction("닫기") { model.close() }
            )
        case .empty, .failed:
            PanelCard(
                model.phase == .empty ? "화면에서 QR을 찾지 못함" : "저장하지 못함",
                primary: PanelAction("다시 찾기") { Task { await model.scan() } },
                secondary: PanelAction("닫기") { model.close() }
            )
        case .saved(let title):
            PanelCard("코드 복사함", subtitle: title, primary: PanelAction("완료") { model.close() }) {
                if model.offersRecoveryCodes {
                    FieldGroup {
                        FieldRow("복구 코드", text: "\(model.recoveryCodes.count)개") {
                            Button("추가") { model.addRecoveryCodes() }
                                .buttonStyle(.capsule(.plain))
                        }
                    }
                }
            }
        case .choosing:
            PanelCard(
                "2단계 인증 추가",
                subtitle: model.website,
                primary: PanelAction("추가하고 코드 복사") { model.save() },
                secondary: PanelAction("닫기") { model.close() }
            ) {
                choosing
            }
        }
    }

    private var choosing: some View {
        VStack(alignment: .leading, spacing: Tokens.Space.grid * 2) {
            if model.codes.count > 1 {
                FieldGroup {
                    ForEach(model.codes) { code in
                        Button {
                            model.choose(code.id)
                        } label: {
                            FieldRow(code.title, text: code.account ?? "") {
                                if code.id == model.chosen {
                                    Image(systemName: "checkmark")
                                        .foregroundStyle(.token(Tokens.Colors.accentIcon))
                                        .accessibilityLabel("고름")
                                }
                            }
                            .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                    }
                }
            }
            FieldGroup {
                if model.codes.count == 1, let code = model.chosenCode {
                    FieldRow(code.title, text: code.account ?? "") { EmptyView() }
                }
                FieldRow("넣을 곳") {
                    targetPicker
                } actions: {
                    if model.isReadingText {
                        ProgressView()
                            .controlSize(.small)
                            .frame(width: Tokens.Size.button, height: Tokens.Size.button)
                            .accessibilityLabel("화면 글자 읽는 중")
                    }
                }
                if !model.recoveryCodes.isEmpty {
                    Toggle(isOn: $model.keepsRecoveryCodes) {
                        FieldRow("복구 코드", text: "\(model.recoveryCodes.count)개") { EmptyView() }
                    }
                    .toggleStyle(.vaultCheckbox)
                }
            }
        }
    }

    @ViewBuilder private var targetPicker: some View {
        if staticRendering || model.fixedItem != nil {
            Text(model.targetTitle)
        } else {
            Menu {
                ForEach(model.chosenCode?.candidates ?? []) { candidate in
                    Button(candidate.username.isEmpty ? candidate.title : "\(candidate.title)  \(candidate.username)") {
                        model.pick(candidate.id)
                    }
                }
                Divider()
                Button("새 로그인") { model.pick(nil) }
            } label: {
                Text(model.targetTitle)
            }
            .menuStyle(.button)
            .buttonStyle(.plain)
            .fixedSize(horizontal: false, vertical: true)
        }
    }
}

// 창이 닫혀 있어도 부를 수 있게 메뉴에 둔다.
public struct ScreenCodeCommands: Commands {
    private let model: ItemsModel

    public init(model: ItemsModel) {
        self.model = model
    }

    public var body: some Commands {
        CommandGroup(after: .newItem) {
            Button("화면에서 QR 찾기") { model.findCodesOnScreen() }
                .keyboardShortcut("o", modifiers: [.command, .shift])
        }
    }
}
#endif
