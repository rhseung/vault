#if !os(watchOS)
import SwiftUI

public struct PanelAction {
    public let title: String
    public let systemImage: String?
    let action: @MainActor () -> Void

    public init(_ title: String, systemImage: String? = nil, action: @escaping @MainActor () -> Void) {
        self.title = title
        self.systemImage = systemImage
        self.action = action
    }
}

// 승인, 시크릿 입력, 화면 QR 같은 요청을 띄우는 공용 틀. Return은 주 동작, Esc는 거절이다.
public struct PanelCard<Content: View>: View {
    private let title: String
    private let subtitle: String?
    private let content: Content
    private let primary: PanelAction
    private let secondary: PanelAction?

    public init(
        _ title: String,
        subtitle: String? = nil,
        primary: PanelAction,
        secondary: PanelAction? = nil,
        @ViewBuilder content: () -> Content
    ) {
        self.title = title
        self.subtitle = subtitle
        self.primary = primary
        self.secondary = secondary
        self.content = content()
    }

    public var body: some View {
        VStack(alignment: .leading, spacing: Tokens.Space.rowLeading) {
            HStack(spacing: Tokens.Space.listItemHorizontal + 2) {
                VaultGlyph()
                    .frame(width: 18, height: 18)
                    .foregroundStyle(.token(Tokens.Colors.accent))
                VStack(alignment: .leading, spacing: Tokens.Space.rowLabelGap) {
                    Text(title)
                        .tokenFont(Tokens.Fonts.bodyStrong)
                        .foregroundStyle(.token(Tokens.Colors.text))
                    if let subtitle {
                        Text(subtitle)
                            .tokenFont(Tokens.Fonts.secondary)
                            .foregroundStyle(.token(Tokens.Colors.textSecondary))
                    }
                }
            }
            content
            HStack(spacing: Tokens.Space.listItemHorizontal) {
                Spacer(minLength: 0)
                if let secondary {
                    button(secondary)
                        .buttonStyle(.capsule(.plain))
                        .keyboardShortcut(.cancelAction)
                }
                button(primary)
                    .buttonStyle(.capsule(.primary))
                    .keyboardShortcut(.defaultAction)
            }
        }
        .padding(Tokens.Space.rowLeading)
        .frame(width: Tokens.Size.panel, alignment: .leading)
        .modifier(PanelSurface())
    }

    private func button(_ action: PanelAction) -> some View {
        Button {
            action.action()
        } label: {
            if let image = action.systemImage {
                Label(action.title, systemImage: image)
            } else {
                Text(action.title)
            }
        }
    }
}

private struct PanelSurface: ViewModifier {
    private let shape = RoundedRectangle(cornerRadius: Tokens.Radius.panel, style: .continuous)

    func body(content: Content) -> some View {
        #if os(macOS)
        // 유리가 테두리와 그림자를 스스로 그리므로 더하지 않는다.
        content
            .environment(\.cardsOnGlass, true)
            .glassEffect(.regular, in: shape)
        #else
        // 아이폰에서는 떠 있지 않고 시트 안의 불투명한 바탕에 놓여 유리에 비칠 것이 없다.
        content
            .background {
                // 그림자를 뷰 전체에 걸면 안쪽 카드와 글자마다 그림자가 생기므로 바탕 도형에만 건다.
                shape
                    .fill(.token(Tokens.Colors.toast))
                    .shadow(color: .black.opacity(0.16), radius: 18, y: 10)
                    .shadow(color: .black.opacity(0.06), radius: 1, y: 1)
            }
            .overlay(shape.strokeBorder(.token(Tokens.Colors.sidebarEdge)))
        #endif
    }
}

extension PanelCard where Content == EmptyView {
    public init(_ title: String, subtitle: String? = nil, primary: PanelAction, secondary: PanelAction? = nil) {
        self.init(title, subtitle: subtitle, primary: primary, secondary: secondary) { EmptyView() }
    }
}
#endif
