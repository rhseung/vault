#if os(macOS)
import SwiftUI
import VaultKit
import VaultUI

public struct SetupView: View {
    @Bindable var model: SetupModel
    let staticRendering: Bool

    public init(model: SetupModel, staticRendering: Bool = false) {
        self.model = model
        self.staticRendering = staticRendering
    }

    public var body: some View {
        VStack(alignment: .leading, spacing: Tokens.Space.sectionGap) {
            HStack(spacing: Tokens.Space.rowLeading) {
                VaultLogo()
                    .frame(width: 48, height: 48)
                VStack(alignment: .leading, spacing: Tokens.Space.grid) {
                    Text("Apple 암호 대신 Vault")
                        .tokenFont(Tokens.Fonts.title)
                        .foregroundStyle(.token(Tokens.Colors.text))
                    HStack(spacing: Tokens.Space.grid * 1.5) {
                        ProgressRing(fraction: Double(model.done) / Double(SetupModel.total))
                        Text("\(model.done) / \(SetupModel.total)")
                            .tokenFont(Tokens.Fonts.secondary)
                            .monospacedDigit()
                            .foregroundStyle(.token(Tokens.Colors.textSecondary))
                    }
                }
            }
            FieldGroup {
                SetupRow("자동완성 제공자", systemImage: "person.badge.key") {
                    if model.providerEnabled {
                        status("Vault", tint: Tokens.Colors.accentText)
                    } else {
                        status("꺼짐", tint: Tokens.Colors.warning)
                        Button("켜기") { Task { await model.turnOnProvider() } }
                            .buttonStyle(.capsule(.primary))
                    }
                }
                SetupRow("Apple 암호에서 가져오기", systemImage: "square.and.arrow.down") {
                    if model.imported { status("가져옴", tint: Tokens.Colors.accentText) }
                    Button("암호 앱 열기") { model.openPasswords() }
                        .buttonStyle(.capsule(model.imported ? .secondary : .primary))
                }
                SetupRow("Safari 확장", systemImage: "safari") {
                    if model.safariEnabled {
                        status("켜짐", tint: Tokens.Colors.accentText)
                    } else {
                        status("꺼짐", tint: Tokens.Colors.warning)
                        Button("설정 열기") { model.openSafariSettings() }
                            .buttonStyle(.capsule(.primary))
                    }
                }
                SetupRow("인증 코드 기본 앱", systemImage: "timer") {
                    Button("설정 열기") { Task { await model.openCodeSettings() } }
                        .buttonStyle(.capsule(model.codesChosen ? .secondary : .primary))
                }
                SetupRow("Touch ID로 열기", systemImage: "touchid") {
                    toggle(.biometry, label: "Touch ID로 열기")
                }
                SetupRow("Apple Watch로 열기", systemImage: "applewatch") {
                    toggle(.watch, label: "Apple Watch로 열기")
                }
            }
        }
        .padding(Tokens.Space.sectionGap + 2)
        .frame(width: 520, alignment: .topLeading)
        .task {
            guard !staticRendering else { return }
            await model.refresh()
        }
    }

    private func status(_ text: String, tint: Token.Color) -> some View {
        Text(text)
            .tokenFont(Tokens.Fonts.label)
            .foregroundStyle(.token(tint))
    }

    private func toggle(_ method: UnlockMethods, label: String) -> some View {
        Toggle(
            label,
            isOn: Binding(
                get: { model.methods.contains(method) },
                set: { model.set(method, on: $0) }
            )
        )
        .labelsHidden()
        .toggleStyle(.switch)
        .tint(.token(Tokens.Colors.accent))
        .controlSize(.small)
    }
}

struct ProgressRing: View {
    let fraction: Double

    var body: some View {
        ZStack {
            Circle().stroke(.token(Tokens.Colors.fill), lineWidth: 2)
            Circle()
                .trim(from: 0, to: fraction)
                .stroke(.token(Tokens.Colors.accent), style: StrokeStyle(lineWidth: 2, lineCap: .round))
                .rotationEffect(.degrees(-90))
        }
        .frame(width: 12, height: 12)
        .accessibilityHidden(true)
    }
}

struct SetupRow<Trailing: View>: View {
    let title: String
    let systemImage: String
    let trailing: Trailing

    init(_ title: String, systemImage: String, @ViewBuilder trailing: () -> Trailing) {
        self.title = title
        self.systemImage = systemImage
        self.trailing = trailing()
    }

    var body: some View {
        HStack(spacing: Tokens.Space.listItemHorizontal + 4) {
            Image(systemName: systemImage)
                .font(.system(size: 12, weight: .medium))
                .foregroundStyle(.token(Tokens.Colors.textSecondary))
                .frame(width: 28, height: 28)
                .background(.token(Tokens.Colors.fill), in: RoundedRectangle(cornerRadius: Tokens.Radius.listIcon, style: .continuous))
                .accessibilityHidden(true)
            Text(title)
                .tokenFont(Tokens.Fonts.bodyStrong)
                .foregroundStyle(.token(Tokens.Colors.text))
                .frame(maxWidth: .infinity, alignment: .leading)
            HStack(spacing: Tokens.Space.grid * 2) {
                trailing
            }
        }
        .padding(.leading, Tokens.Space.rowLeading - 2)
        .padding(.trailing, Tokens.Space.rowLeading - 2)
        .frame(minHeight: Tokens.Space.row)
    }
}
#endif
