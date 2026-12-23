import SwiftUI
import VaultUI

// 숨긴 값은 보기를 누를 때만 코어에서 꺼낸다. CopyFieldRow는 값을 미리 받아야 해서 따로 둔다.
struct ConcealedFieldRow: View {
    let label: String
    let value: String?
    let copy: @MainActor (@escaping @MainActor () -> Void) -> Void
    let toggle: @MainActor () -> Void
    @State private var copied = false
    @State private var large = false

    var body: some View {
        FieldRow(copied ? "복사됨" : label, highlighted: copied) {
            Text(value ?? String(repeating: "•", count: 10))
                .lineLimit(value == nil ? 1 : nil)
        } actions: {
            if let value {
                Button {
                    large = true
                } label: {
                    Image(systemName: "textformat.size")
                }
                .buttonStyle(.icon)
                .accessibilityLabel("크게 보기")
                .popover(isPresented: $large) {
                    LargeType(value)
                        .padding(Tokens.Space.sectionGap)
                        .onGlass()
                        .presentationCompactAdaptation(.sheet)
                }
            }
            Button(action: toggle) {
                Image(systemName: value == nil ? "eye" : "eye.slash")
            }
            .buttonStyle(.icon)
            .accessibilityLabel(value == nil ? "보기" : "가리기")
        }
        .contentShape(Rectangle())
        .onTapGesture(perform: perform)
        .accessibilityAddTraits(.isButton)
        .accessibilityAction(named: "복사", perform)
    }

    private func perform() {
        copy {
            copied = true
            Task { @MainActor in
                try? await Task.sleep(for: .seconds(1.2))
                copied = false
            }
        }
    }
}
