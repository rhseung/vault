#if os(macOS)
import SwiftUI
import VaultUI

struct FieldHistorySheet: View {
    let model: ItemsModel
    let field: ItemDetail.Field
    private let preset: Bool
    private let staticRendering: Bool
    private let done: () -> Void
    @State private var entries: [FieldRevision]
    @State private var shown: Set<String>

    init(
        model: ItemsModel,
        field: ItemDetail.Field,
        initial: [FieldRevision]? = nil,
        shown: Set<String> = [],
        staticRendering: Bool = false,
        done: @escaping () -> Void
    ) {
        self.model = model
        self.field = field
        self.staticRendering = staticRendering
        self.done = done
        preset = initial != nil
        _entries = State(initialValue: initial ?? [])
        _shown = State(initialValue: shown)
    }

    var body: some View {
        VStack(alignment: .leading, spacing: Tokens.Space.sectionGap) {
            Text("\(field.label) 기록")
                .tokenFont(Tokens.Fonts.title)
                .foregroundStyle(.token(Tokens.Colors.text))
            if entries.isEmpty {
                Text("기록 없음")
                    .tokenFont(Tokens.Fonts.body)
                    .foregroundStyle(.token(Tokens.Colors.textSecondary))
                    .frame(maxWidth: .infinity, minHeight: 80)
            } else if staticRendering {
                rows
            } else {
                PaneScroll { rows }
            }
            HStack {
                Spacer()
                Button("닫기", action: done)
                    .buttonStyle(.capsule())
                    .keyboardShortcut(.cancelAction)
            }
        }
        .padding(Tokens.Space.sectionGap)
        .frame(width: 440)
        .frame(maxHeight: 520)
        .background(.token(Tokens.Colors.background))
        .onAppear {
            if !preset { entries = model.fieldHistory(field.id, approved: field.reauth == true) }
        }
    }

    private var rows: some View {
        FieldGroup {
            ForEach(entries) { entry in
                FieldRow(Self.when(entry.date)) {
                    Text(shown.contains(entry.id) ? entry.value : String(repeating: "•", count: 10))
                        .monospacedDigit()
                        .lineLimit(shown.contains(entry.id) ? nil : 1)
                } actions: {
                    actions(for: entry)
                }
            }
        }
    }

    // 화면 글이 한국어라 날짜도 한국어로 맞춘다.
    static func when(_ date: Date) -> String {
        date.formatted(.dateTime.year().month().day().hour().minute().locale(Locale(identifier: "ko_KR")))
    }

    @ViewBuilder private func actions(for entry: FieldRevision) -> some View {
        Button {
            if shown.contains(entry.id) { shown.remove(entry.id) } else { shown.insert(entry.id) }
        } label: {
            Image(systemName: shown.contains(entry.id) ? "eye.slash" : "eye")
        }
        .buttonStyle(.icon)
        .accessibilityLabel(shown.contains(entry.id) ? "가리기" : "보기")
        Button {
            model.copyRaw(entry.value)
        } label: {
            Image(systemName: "doc.on.doc")
        }
        .buttonStyle(.icon)
        .accessibilityLabel("복사")
        Button("되돌리기") {
            model.restore(entry, field: field.id)
            entries = model.fieldHistory(field.id, approved: field.reauth == true)
        }
        .buttonStyle(.capsule())
    }
}
#endif
