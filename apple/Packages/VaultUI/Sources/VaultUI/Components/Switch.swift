import SwiftUI

// 시스템 스위치는 AppKit 컨트롤이라 ImageRenderer 스냅숏에 그려지지 않고, 켜진 색도 제이드로 맞추기 어렵다.
public struct VaultSwitchStyle: ToggleStyle {
    public init() {}

    public func makeBody(configuration: Configuration) -> some View {
        HStack(spacing: Tokens.Space.grid) {
            configuration.label
            Capsule()
                .fill(configuration.isOn ? SwiftUI.Color(Tokens.Colors.accent) : SwiftUI.Color(Tokens.Colors.outline))
                .frame(width: 32, height: 18)
                .overlay(alignment: configuration.isOn ? .trailing : .leading) {
                    Circle()
                        .fill(.white)
                        .padding(2)
                }
                .animation(.snappy(duration: 0.15), value: configuration.isOn)
                .contentShape(Capsule())
                .onTapGesture { configuration.isOn.toggle() }
                .accessibilityAddTraits(.isButton)
        }
    }
}

extension ToggleStyle where Self == VaultSwitchStyle {
    public static var vaultSwitch: VaultSwitchStyle { VaultSwitchStyle() }
}
