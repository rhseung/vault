#if os(macOS)
import SwiftUI
import VaultKit
import VaultUI

public struct SetupView: View {
    @Bindable var model: SetupModel
    let staticRendering: Bool

    public static let title = "이 Mac을 Vault로"

    public init(model: SetupModel, staticRendering: Bool = false) {
        self.model = model
        self.staticRendering = staticRendering
    }

    public var body: some View {
        Group {
            if staticRendering {
                content
            } else {
                ScrollView { content }
            }
        }
        .frame(width: 520, alignment: .topLeading)
        .frame(maxHeight: 760)
        .task {
            guard !staticRendering else { return }
            await model.refresh()
        }
    }

    private var content: some View {
        VStack(alignment: .leading, spacing: Tokens.Space.sectionGap) {
            header
            if !model.sources.isEmpty {
                FieldGroup("옮겨 오기") {
                    ForEach(model.sources) { source in
                        SetupRow(source.name, icon: appIcon(source.bundleID, name: source.name)) {
                            sourceActions(source)
                        }
                    }
                }
            }
            FieldGroup("Vault로 채우기") {
                SetupRow("자동완성 제공자", icon: symbol("person.badge.key")) {
                    if model.providerEnabled {
                        done
                    } else {
                        Button("켜기") { Task { await model.turnOnProvider() } }
                            .buttonStyle(.capsule(.primary))
                    }
                }
                SetupRow("Safari 확장", icon: appIcon("com.apple.Safari", name: "Safari")) {
                    if model.safariEnabled {
                        done
                    } else {
                        Button("설정 열기") { model.openSafariSettings() }
                            .buttonStyle(.capsule(.primary))
                    }
                }
                ForEach(model.browsers) { browser in
                    SetupRow("\(browser.name) 확장", icon: appIcon(browser.bundleID, name: browser.name)) {
                        if model.connected.contains(browser.id) {
                            done
                        } else {
                            Button("연결") { model.connect(browser) }
                                .buttonStyle(.capsule(.primary))
                        }
                    }
                }
                SetupRow("인증 코드 기본 앱", icon: symbol("timer")) {
                    if model.codesChosen {
                        done
                    } else {
                        Button("설정 열기") { Task { await model.openCodeSettings() } }
                            .buttonStyle(.capsule(.primary))
                    }
                }
            }
            FieldGroup("잠금 해제") {
                SetupRow("Touch ID", icon: symbol("touchid")) {
                    toggle(.biometry, label: "Touch ID로 열기")
                }
                SetupRow("Apple Watch", icon: symbol("applewatch")) {
                    toggle(.watch, label: "Apple Watch로 열기")
                }
            }
        }
        .padding(Tokens.Space.sectionGap + 2)
    }

    private var header: some View {
        HStack(spacing: Tokens.Space.rowLeading) {
            VaultLogo()
                .frame(width: 48, height: 48)
            VStack(alignment: .leading, spacing: Tokens.Space.grid) {
                Text(Self.title)
                    .tokenFont(Tokens.Fonts.title)
                    .foregroundStyle(.token(Tokens.Colors.text))
                HStack(spacing: Tokens.Space.grid * 1.5) {
                    ProgressRing(fraction: model.total == 0 ? 0 : Double(model.done) / Double(model.total))
                    Text("\(model.done) / \(model.total)")
                        .tokenFont(Tokens.Fonts.secondary)
                        .monospacedDigit()
                        .foregroundStyle(.token(Tokens.Colors.textSecondary))
                }
            }
        }
    }

    @ViewBuilder private func sourceActions(_ source: MoveSource) -> some View {
        if let count = model.moved[source.id] {
            if count > 0 {
                Text("\(count)개")
                    .tokenFont(Tokens.Fonts.secondary)
                    .monospacedDigit()
                    .foregroundStyle(.token(Tokens.Colors.textSecondary))
            }
            if model.turnedOff.contains(source.id) {
                done
            } else {
                Button("끄기") { Task { await model.turnOff(source) } }
                    .buttonStyle(.capsule(.primary))
                    .help("\(source.name)의 비밀번호 저장과 자동 채우기를 끕니다")
            }
        } else {
            Button("가져오기") { Task { await model.move(source) } }
                .buttonStyle(.capsule(.primary))
        }
    }

    private var done: some View {
        Image(systemName: "checkmark")
            .font(.system(size: 13, weight: .semibold))
            .foregroundStyle(.token(Tokens.Colors.accentText))
            .frame(height: Tokens.Size.listIcon)
            .accessibilityLabel("완료")
    }

    private func appIcon(_ bundleID: String, name: String) -> AnyView {
        if let image = model.icon(bundleID: bundleID) {
            return AnyView(Image(nsImage: image).resizable().interpolation(.high))
        }
        return AnyView(
            ItemIcon(type: "login", title: name)
                .clipShape(RoundedRectangle(cornerRadius: Tokens.Radius.listIcon, style: .continuous))
        )
    }

    private func symbol(_ name: String) -> AnyView {
        AnyView(
            Image(systemName: name)
                .font(.system(size: 12, weight: .medium))
                .foregroundStyle(.token(ItemSwatch.sage.glyph))
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .background(
                    .token(ItemSwatch.sage.background),
                    in: RoundedRectangle(cornerRadius: Tokens.Radius.listIcon, style: .continuous)
                )
                .accessibilityHidden(true)
        )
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
        .toggleStyle(.vaultSwitch)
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
    let icon: AnyView
    let trailing: Trailing

    init(_ title: String, icon: AnyView, @ViewBuilder trailing: () -> Trailing) {
        self.title = title
        self.icon = icon
        self.trailing = trailing()
    }

    var body: some View {
        HStack(spacing: Tokens.Space.listItemHorizontal + 4) {
            icon
                .frame(width: Tokens.Size.listIcon, height: Tokens.Size.listIcon)
                .accessibilityHidden(true)
            Text(title)
                .tokenFont(Tokens.Fonts.bodyStrong)
                .foregroundStyle(.token(Tokens.Colors.text))
                .frame(maxWidth: .infinity, alignment: .leading)
            HStack(spacing: Tokens.Space.grid * 2) {
                trailing
            }
        }
        .padding(.horizontal, Tokens.Space.rowLeading - 2)
        .frame(minHeight: Tokens.Space.row)
    }
}
#endif
