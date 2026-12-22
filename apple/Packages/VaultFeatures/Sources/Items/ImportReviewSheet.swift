#if os(macOS)
import SwiftUI
import VaultKit
import VaultUI

struct ImportReviewSheet: View {
    let model: ItemsModel
    @Bindable var review: ImportReview
    var staticRendering = false
    let done: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: Tokens.Space.sectionGap) {
            VStack(alignment: .leading, spacing: Tokens.Space.rowLabelGap) {
                Text(title)
                    .tokenFont(Tokens.Fonts.title)
                    .foregroundStyle(.token(Tokens.Colors.text))
                Text(review.source)
                    .tokenFont(Tokens.Fonts.secondary)
                    .foregroundStyle(.token(Tokens.Colors.textSecondary))
            }
            if staticRendering {
                content
            } else {
                PaneScroll { content }
            }
            footer
        }
        .padding(Tokens.Space.sectionGap)
        .frame(width: 460)
        .frame(maxHeight: 600)
        .background(.token(Tokens.Colors.background))
    }

    private var title: String {
        switch review.phase {
        case .review: "가져오기 \(review.preview.total)개"
        case .done(let count): "\(count)개 가져옴"
        }
    }

    private var content: some View {
        VStack(alignment: .leading, spacing: Tokens.Space.sectionGap) {
            if review.phase == .review {
                FieldGroup("종류") {
                    ForEach(review.types, id: \.name) { type in
                        FieldRow(type.name, text: "\(type.count)개") { EmptyView() }
                    }
                }
                if !review.preview.converted.isEmpty {
                    FieldGroup("바뀌는 종류") {
                        ForEach(review.preview.converted, id: \.from) { converted in
                            FieldRow(converted.from, text: ImportReview.typeName(converted.to)) {
                                Text("\(converted.count)개")
                                    .monospacedDigit()
                                    .foregroundStyle(.token(Tokens.Colors.textSecondary))
                            }
                        }
                    }
                }
                if !review.preview.duplicates.isEmpty {
                    duplicates
                }
            }
            if !review.skipped.isEmpty {
                FieldGroup("못 옮기는 항목") {
                    ForEach(Array(review.skipped.enumerated()), id: \.offset) { _, skipped in
                        FieldRow(skipped.title.isEmpty ? "제목 없음" : skipped.title, text: skipped.reason) { EmptyView() }
                    }
                }
            }
        }
    }

    private var duplicates: some View {
        FieldGroup("이미 있는 항목") {
            FieldRow("\(review.preview.duplicates.count)개") {
                Text(review.preview.duplicates.prefix(3).map(\.title).joined(separator: ", "))
            } actions: {
                SegmentBar(
                    selection: $review.duplicates,
                    options: [(.merge, "합치기"), (.skip, "건너뛰기"), (.keep, "둘 다 두기")]
                )
            }
        }
    }

    @ViewBuilder private var footer: some View {
        HStack(spacing: Tokens.Space.grid * 2) {
            if case .done = review.phase, review.file != nil, !review.fileRemoved {
                Button("내보낸 파일 휴지통으로") { review.removeFile() }
                    .buttonStyle(.capsule(.destructive))
            }
            Spacer()
            switch review.phase {
            case .review:
                Button("취소", action: done)
                    .buttonStyle(.capsule())
                    .keyboardShortcut(.cancelAction)
                Button("가져오기") { model.applyImport(review) }
                    .buttonStyle(.capsule(.primary))
                    .keyboardShortcut(.defaultAction)
            case .done:
                Button("완료", action: done)
                    .buttonStyle(.capsule(.primary))
                    .keyboardShortcut(.defaultAction)
            }
        }
    }
}
#endif
