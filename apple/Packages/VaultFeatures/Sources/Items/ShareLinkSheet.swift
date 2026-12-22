#if !os(watchOS)
import SwiftUI
import VaultKit
import VaultUI

extension ItemsModel {
    var canShareLink: Bool { links != nil && vault == nil }

    func makeLink(hours: Int) async throws -> URL {
        guard let links, let id = selection else { throw CocoaError(.featureUnsupported) }
        return try await links.create(item: id, title: detail?.title ?? "", hours: hours, engine: engine)
    }
}

// 고른 기간이 지나면 열리지 않는 링크. 링크는 이 창에서 한 번만 보여 준다.
struct ShareLinkSheet: View {
    let model: ItemsModel?
    let title: String
    var preview: URL?
    let close: () -> Void
    @State private var hours = 24
    @State private var made: URL?
    @State private var failed = false
    @State private var working = false

    private var link: URL? { made ?? preview }

    var body: some View {
        VStack(alignment: .leading, spacing: Tokens.Space.sectionGap) {
            Text("\(title) 공유 링크")
                .tokenFont(Tokens.Fonts.title)
                .foregroundStyle(.token(Tokens.Colors.text))
                .lineLimit(1)
            if let link {
                FieldGroup {
                    FieldRow("링크") {
                        Text(link.absoluteString).truncationMode(.middle)
                    } actions: {
                        Button("복사") { model?.copyRaw(link.absoluteString) }
                            .buttonStyle(.capsule(.primary))
                    }
                }
            } else {
                HStack(spacing: Tokens.Space.grid * 2) {
                    ForEach(ShareLinks.hourChoices, id: \.self) { choice in
                        Button(Self.label(choice)) { hours = choice }
                            .buttonStyle(.capsule(choice == hours ? .primary : .secondary))
                    }
                }
            }
            if failed {
                Text("링크를 만들지 못함")
                    .tokenFont(Tokens.Fonts.secondary)
                    .foregroundStyle(.token(Tokens.Colors.warning))
            }
            HStack(spacing: Tokens.Space.grid * 2) {
                Spacer()
                Button(link == nil ? "취소" : "닫기", action: close)
                    .buttonStyle(.capsule())
                    .keyboardShortcut(.cancelAction)
                if link == nil {
                    Button("링크 만들기", action: make)
                        .buttonStyle(.capsule(.primary))
                        .keyboardShortcut(.defaultAction)
                        .disabled(working)
                }
            }
        }
        .padding(Tokens.Space.sectionGap)
        #if os(macOS)
            .frame(width: 440)
        #endif
        .background(.token(Tokens.Colors.background))
    }

    private func make() {
        guard let model else { return }
        working = true
        Task {
            do {
                made = try await model.makeLink(hours: hours)
                failed = false
            } catch {
                failed = true
            }
            working = false
        }
    }

    static func label(_ hours: Int) -> String {
        switch hours {
        case ..<24: "\(hours)시간"
        default: "\(hours / 24)일"
        }
    }
}
#endif
