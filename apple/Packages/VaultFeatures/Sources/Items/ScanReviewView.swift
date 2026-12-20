import SwiftUI
import VaultUI

// 사진에서 읽은 칸을 저장 전에 고친다. 숨김 칸도 확인해야 하므로 값을 그대로 보여 준다.
struct ScanReviewView: View {
    @State private var draft: ScanDraft
    private let save: (ScanDraft) -> Void
    private let retake: () -> Void
    private let staticRendering: Bool

    init(
        draft: ScanDraft,
        staticRendering: Bool = false,
        save: @escaping (ScanDraft) -> Void,
        retake: @escaping () -> Void
    ) {
        _draft = State(initialValue: draft)
        self.staticRendering = staticRendering
        self.save = save
        self.retake = retake
    }

    var body: some View {
        VStack(alignment: .leading, spacing: Tokens.Space.sectionGap) {
            FieldGroup {
                FieldRow("이름") {
                    input("이름", text: $draft.title)
                }
            }
            FieldGroup {
                ForEach($draft.fields) { $field in
                    FieldRow(field.label) {
                        input(field.label, text: $field.value)
                            .tokenFont(field.id == "number" ? Tokens.Fonts.bodyStrong : Tokens.Fonts.body)
                            .monospacedDigit()
                    }
                }
            }
            HStack(spacing: Tokens.Space.groupGap) {
                Button("다시 찍기", action: retake)
                    .buttonStyle(.capsule())
                Spacer()
                Button("저장") { save(draft) }
                    .buttonStyle(.capsule(.primary))
                    .disabled(draft.filled.isEmpty)
            }
        }
        .padding(Tokens.Space.sectionGap)
        .background(.token(Tokens.Colors.background))
    }

    // ImageRenderer는 UIKit 입력란을 그리지 못해 스냅숏에서는 글자로 그린다.
    @ViewBuilder
    private func input(_ placeholder: String, text: Binding<String>) -> some View {
        if staticRendering {
            Text(text.wrappedValue.isEmpty ? placeholder : text.wrappedValue)
                .foregroundStyle(.token(text.wrappedValue.isEmpty ? Tokens.Colors.textTertiary : Tokens.Colors.text))
                .frame(maxWidth: .infinity, alignment: .leading)
        } else {
            TextField(placeholder, text: text)
                .textFieldStyle(.plain)
        }
    }
}
