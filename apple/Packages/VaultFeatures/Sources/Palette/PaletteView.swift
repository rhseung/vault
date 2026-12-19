#if os(macOS)
import SwiftUI
import VaultKit
import VaultUI

public struct PaletteView: View {
    @Bindable var model: PaletteModel
    let staticRendering: Bool
    let close: () -> Void
    @FocusState private var focused: Bool

    public static let width: Double = 560
    private static let visibleRows = 7

    public init(model: PaletteModel, staticRendering: Bool = false, close: @escaping () -> Void = {}) {
        self.model = model
        self.staticRendering = staticRendering
        self.close = close
    }

    public var body: some View {
        VStack(spacing: 0) {
            searchRow
            Hairline()
            if !model.rows.isEmpty {
                VStack(spacing: Tokens.Space.listGap) {
                    ForEach(Array(model.rows.prefix(Self.visibleRows).enumerated()), id: \.element.id) { index, row in
                        PaletteRowView(row: row, selected: index == model.selected)
                            .contentShape(Rectangle())
                            .onTapGesture { model.pick(row) }
                            .accessibilityAddTraits(.isButton)
                    }
                }
                .padding(Tokens.Space.listPadding)
            }
            hints
        }
        .frame(width: Self.width)
        .background(.regularMaterial, in: RoundedRectangle(cornerRadius: Tokens.Radius.window, style: .continuous))
        .overlay(
            RoundedRectangle(cornerRadius: Tokens.Radius.window, style: .continuous)
                .strokeBorder(.token(Tokens.Colors.separator))
        )
        .onAppear { focused = true }
    }

    private func handled(_ key: PaletteKey) -> KeyPress.Result {
        model.press(key) ? .handled : .ignored
    }

    private var searchRow: some View {
        HStack(spacing: Tokens.Space.grid * 2.5) {
            VaultGlyph()
                .foregroundStyle(.token(Tokens.Colors.accentIcon))
                .frame(width: 22, height: 22)
            if let opened = model.opened {
                Text(opened.title)
                    .tokenFont(Tokens.Fonts.label)
                    .foregroundStyle(.token(Tokens.Colors.accentText))
                    .padding(.horizontal, Tokens.Space.grid * 2)
                    .padding(.vertical, Tokens.Space.grid)
                    .background(.token(Tokens.Colors.accentSoft), in: Capsule())
            }
            if staticRendering {
                Text(model.query.isEmpty ? "검색" : model.query)
                    .foregroundStyle(.token(model.query.isEmpty ? Tokens.Colors.textTertiary : Tokens.Colors.text))
                    .frame(maxWidth: .infinity, alignment: .leading)
            } else {
                // 입력란이 화살표와 리턴을 먼저 먹으므로 키는 입력란에서 가로챈다.
                TextField("검색", text: $model.query)
                    .textFieldStyle(.plain)
                    .focused($focused)
                    .onKeyPress(.upArrow) { handled(.up) }
                    .onKeyPress(.downArrow) { handled(.down) }
                    .onKeyPress(.rightArrow) { model.query.isEmpty ? handled(.right) : .ignored }
                    .onKeyPress(.leftArrow) { model.query.isEmpty ? handled(.left) : .ignored }
                    .onKeyPress(.escape) {
                        close()
                        return .handled
                    }
                    .onKeyPress(keys: [.return]) { press in
                        if press.modifiers.contains(.command) { return handled(.commandEnter) }
                        return handled(press.modifiers.contains(.option) ? .optionEnter : .enter)
                    }
                    .onKeyPress(keys: ["c", "l"]) { press in
                        guard press.modifiers.contains(.command) else { return .ignored }
                        return handled(press.characters == "c" ? .copy : .large)
                    }
            }
        }
        .font(.system(size: 17))
        .padding(.horizontal, Tokens.Space.rowLeading + 2)
        .frame(height: 52)
    }

    private var hints: some View {
        HStack(spacing: Tokens.Space.grid * 4) {
            if model.opened == nil {
                hint("↩", primaryHint)
                hint("⌘C", "복사")
                if model.linking {
                    hint("⌘↩", "이 앱에 기억")
                } else {
                    hint("⌥↩", "코드 입력")
                }
            } else {
                hint("↩", "입력")
                hint("⌘L", "크게 보기")
                hint("←", "뒤로")
            }
            Spacer()
            KeyCap("esc")
        }
        .padding(.horizontal, Tokens.Space.rowLeading)
        .padding(.vertical, Tokens.Space.grid * 2.5)
    }

    private var primaryHint: String {
        guard let row = model.current else { return "입력" }
        if row.kind == .code { return "코드 입력" }
        return row.type == "login" ? "아이디, 비밀번호 입력" : "필드 고르기"
    }

    private func hint(_ key: String, _ title: String) -> some View {
        HStack(spacing: Tokens.Space.grid * 1.5) {
            KeyCap(key)
            Text(title)
                .tokenFont(Tokens.Fonts.secondary)
                .foregroundStyle(.token(Tokens.Colors.textSecondary))
        }
    }
}

struct KeyCap: View {
    let key: String

    init(_ key: String) { self.key = key }

    var body: some View {
        Text(verbatim: key)
            .font(.system(size: 11, weight: .medium))
            .foregroundStyle(.token(Tokens.Colors.textSecondary))
            .padding(.horizontal, 5)
            .frame(minWidth: 20, minHeight: 18)
            .background(.token(Tokens.Colors.fill), in: RoundedRectangle(cornerRadius: 4, style: .continuous))
    }
}

struct PaletteRowView: View {
    let row: PaletteRow
    let selected: Bool

    var body: some View {
        HStack(spacing: Tokens.Space.listItemHorizontal + 2) {
            icon
                .frame(width: Tokens.Size.listIcon + 4, height: Tokens.Size.listIcon + 4)
                .clipShape(RoundedRectangle(cornerRadius: Tokens.Radius.listIcon, style: .continuous))
            VStack(alignment: .leading, spacing: 0) {
                Text(row.title)
                    .tokenFont(Tokens.Fonts.bodyStrong)
                    .foregroundStyle(
                        selected ? AnyShapeStyle(.token(Tokens.Colors.onAccent)) : AnyShapeStyle(.token(Tokens.Colors.text))
                    )
                if !row.subtitle.isEmpty {
                    Text(row.subtitle)
                        .tokenFont(Tokens.Fonts.secondary)
                        .foregroundStyle(
                            selected
                                ? AnyShapeStyle(.token(Tokens.Colors.onAccent).opacity(0.8))
                                : AnyShapeStyle(.token(Tokens.Colors.textSecondary))
                        )
                }
            }
            .lineLimit(1)
            .frame(maxWidth: .infinity, alignment: .leading)
            trailing
        }
        .padding(.horizontal, Tokens.Space.listItemHorizontal)
        .padding(.vertical, Tokens.Space.listItemVertical)
        .background(
            selected ? AnyShapeStyle(.token(Tokens.Colors.accent)) : AnyShapeStyle(.clear),
            in: RoundedRectangle(cornerRadius: Tokens.Radius.listItem, style: .continuous)
        )
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(selected ? .isSelected : [])
    }

    @ViewBuilder private var icon: some View {
        switch row.kind {
        case .item:
            MonogramIcon(
                row.title.isEmpty ? "?" : row.title,
                background: .token(Tokens.Colors.fill),
                foreground: .token(Tokens.Colors.textSecondary)
            )
        case .code:
            symbol("timer")
        case .field(_, let concealed):
            symbol(concealed ? "key.horizontal" : "character.cursor.ibeam")
        }
    }

    private func symbol(_ name: String) -> some View {
        Image(systemName: name)
            .font(.system(size: 12, weight: .medium))
            .foregroundStyle(.token(Tokens.Colors.textSecondary))
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .background(.token(Tokens.Colors.fill))
            .accessibilityHidden(true)
    }

    @ViewBuilder private var trailing: some View {
        if selected {
            Text(verbatim: "↩ 입력")
                .tokenFont(Tokens.Fonts.secondary)
                .foregroundStyle(.token(Tokens.Colors.onAccent))
        } else if row.kind == .code {
            KeyCap("⌥↩")
        }
    }
}
#endif
