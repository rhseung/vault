import SwiftUI
import VaultKit
import VaultUI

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
