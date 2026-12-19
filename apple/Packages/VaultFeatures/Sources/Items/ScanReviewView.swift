import SwiftUI
import VaultUI

// 사진에서 읽은 칸을 저장 전에 고친다. 숨김 칸도 확인해야 하므로 값을 그대로 보여 준다.
struct ScanReviewView: View {
    @State private var draft: ScanDraft
    private let save: (ScanDraft) -> Void
    private let retake: () -> Void

    init(draft: ScanDraft, save: @escaping (ScanDraft) -> Void, retake: @escaping () -> Void) {
        _draft = State(initialValue: draft)
        self.save = save
        self.retake = retake
    }

    var body: some View {
        VStack(alignment: .leading, spacing: Tokens.Space.sectionGap) {
            FieldGroup {
                FieldRow("이름") {
                    TextField("이름", text: $draft.title)
                        .textFieldStyle(.plain)
                }
            }
            FieldGroup {
                ForEach($draft.fields) { $field in
                    FieldRow(field.label) {
                        TextField(field.label, text: $field.value)
                            .textFieldStyle(.plain)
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
}
