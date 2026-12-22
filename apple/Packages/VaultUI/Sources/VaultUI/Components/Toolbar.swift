#if !os(watchOS)
import SwiftUI

// Folio의 툴바 줄 규칙: 줄 위의 것은 모두 같은 바탕, 테두리, 높이의 캡슐에 담는다. 유리 위에 불투명한 칸을 두면 혼자 떠 보이므로
// 바탕은 글자색을 옅게 깐다.
public enum ToolbarMetrics {
    public static let button: CGFloat = 32
    static let wash = 0.06
    static let edge = 0.12
    static let hover = 0.08
    static let pressed = 0.14
    static let glyph: CGFloat = 15
}

extension View {
    public func toolbarField() -> some View {
        padding(.horizontal, Tokens.Space.grid * 3)
            .frame(height: ToolbarMetrics.button)
            .modifier(ToolbarSurface())
    }

    public func toolbarGroup() -> some View {
        frame(height: ToolbarMetrics.button).modifier(ToolbarSurface())
    }
}

private struct ToolbarSurface: ViewModifier {
    func body(content: Content) -> some View {
        content
            .background(SwiftUI.Color(Tokens.Colors.text).opacity(ToolbarMetrics.wash), in: Capsule())
            .overlay { Capsule().strokeBorder(SwiftUI.Color(Tokens.Colors.text).opacity(ToolbarMetrics.edge)) }
    }
}

public struct ToolbarButtonStyle: ButtonStyle {
    public func makeBody(configuration: Configuration) -> some View {
        ToolbarButton(configuration: configuration)
    }
}

private struct ToolbarButton: View {
    let configuration: ButtonStyleConfiguration
    @Environment(\.isEnabled) private var isEnabled
    @State private var hovering = false

    var body: some View {
        configuration.label
            .labelStyle(.iconOnly)
            .font(.system(size: ToolbarMetrics.glyph))
            .foregroundStyle(.token(Tokens.Colors.text))
            .frame(minWidth: ToolbarMetrics.button, minHeight: ToolbarMetrics.button)
            .background {
                Capsule().fill(SwiftUI.Color(Tokens.Colors.text)).opacity(highlight).padding(2)
            }
            .contentShape(Capsule())
            .opacity(isEnabled ? 1 : 0.4)
            .onHover { hovering = $0 }
    }

    private var highlight: Double {
        configuration.isPressed ? ToolbarMetrics.pressed : hovering && isEnabled ? ToolbarMetrics.hover : 0
    }
}

extension ButtonStyle where Self == ToolbarButtonStyle {
    public static var toolbar: ToolbarButtonStyle { ToolbarButtonStyle() }
}
#endif
