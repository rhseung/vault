import SwiftUI

// 여러 개 중에 고르는 자리에 쓴다. 바로 켜고 끄는 설정은 vaultSwitch.
// 라벨까지 눌러 고를 수 있게 상자와 라벨을 한 줄로 묶는다.
// 전체 선택처럼 Toggle(sources:)로 만들면 일부만 켜졌을 때 가로줄을 그린다.
public struct VaultCheckboxStyle: ToggleStyle {
    public init() {}

    public func makeBody(configuration: Configuration) -> some View {
        let shape = RoundedRectangle(cornerRadius: Tokens.Radius.checkbox, style: .continuous)
        let filled = configuration.isOn || configuration.isMixed
        HStack(spacing: 0) {
            shape
                .fill(filled ? AnyShapeStyle(.surface(Tokens.Colors.accent)) : AnyShapeStyle(.clear))
                .overlay {
                    if !filled {
                        shape.strokeBorder(.surface(Tokens.Colors.outline), lineWidth: 1.5)
                    }
                }
                .overlay {
                    if filled {
                        Image(systemName: configuration.isMixed ? "minus" : "checkmark")
                            .font(.system(size: 10, weight: .bold))
                            .foregroundStyle(.token(Tokens.Colors.onAccent))
                    }
                }
                .frame(width: Tokens.Size.checkbox, height: Tokens.Size.checkbox)
                .padding(.leading, Tokens.Space.rowLeading)
            configuration.label
        }
        .contentShape(Rectangle())
        .onTapGesture { configuration.isOn.toggle() }
        .accessibilityElement(children: .ignore)
        .accessibilityRepresentation {
            Toggle(isOn: configuration.$isOn) { configuration.label }
        }
    }
}

extension ToggleStyle where Self == VaultCheckboxStyle {
    public static var vaultCheckbox: VaultCheckboxStyle { VaultCheckboxStyle() }
}
