import SwiftUI
import VaultKit
import VaultUI
import WidgetKit

@main
struct VaultWidgets: WidgetBundle {
    var body: some Widget {
        CodesWidget()
    }
}

struct CodesWidget: Widget {
    var body: some WidgetConfiguration {
        StaticConfiguration(kind: "codes", provider: CodesProvider()) { entry in
            CodesView(entry: entry)
                .containerBackground(.token(Tokens.Colors.background), for: .widget)
        }
        .configurationDisplayName("인증 코드")
        .supportedFamilies([.systemSmall, .systemMedium])
    }
}

struct CodesEntry: TimelineEntry {
    let date: Date
    let codes: [WidgetCode]
}

// 코드는 30초마다 바뀌므로 다음 10분의 주기 경계마다 항목을 미리 만든다. 값은 항목 시각에 그때 계산한다.
struct CodesProvider: TimelineProvider {
    func placeholder(in context: Context) -> CodesEntry {
        CodesEntry(date: .now, codes: [])
    }

    func getSnapshot(in context: Context, completion: @escaping (CodesEntry) -> Void) {
        completion(CodesEntry(date: .now, codes: WidgetCodeStore().load()))
    }

    func getTimeline(in context: Context, completion: @escaping (Timeline<CodesEntry>) -> Void) {
        let codes = WidgetCodeStore().load()
        let now = Date.now.timeIntervalSince1970
        let start = (now / 30).rounded(.down) * 30
        let dates = [Date.now] + (1...20).map { Date(timeIntervalSince1970: start + Double($0) * 30) }
        completion(Timeline(entries: dates.map { CodesEntry(date: $0, codes: codes) }, policy: .atEnd))
    }
}

struct CodesView: View {
    let entry: CodesEntry
    @Environment(\.widgetFamily) private var family

    private var shown: [WidgetCode] {
        Array(entry.codes.prefix(family == .systemSmall ? 2 : 3))
    }

    var body: some View {
        if shown.isEmpty {
            Text("즐겨찾기 인증 코드 없음")
                .tokenFont(Tokens.Fonts.bodyStrong)
                .foregroundStyle(.token(Tokens.Colors.textSecondary))
                .multilineTextAlignment(.center)
        } else {
            VStack(alignment: .leading, spacing: Tokens.Space.groupGap) {
                ForEach(shown) { code in
                    CodeRow(code: code, date: entry.date, compact: family == .systemSmall)
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        }
    }
}

struct CodeRow: View {
    let code: WidgetCode
    let date: Date
    let compact: Bool

    var body: some View {
        if let now = code.code(at: date) {
            HStack(alignment: .center, spacing: Tokens.Space.groupGap) {
                VStack(alignment: .leading, spacing: 0) {
                    Text(code.title)
                        .tokenFont(Tokens.Fonts.label)
                        .foregroundStyle(.token(Tokens.Colors.textSecondary))
                        .lineLimit(1)
                    Text(Self.grouped(now.code))
                        .font(.system(size: compact ? 20 : 24, weight: .semibold).monospacedDigit())
                        .foregroundStyle(.token(Tokens.Colors.text))
                }
                Spacer(minLength: 0)
                ProgressView(timerInterval: date...date.addingTimeInterval(Double(now.remaining)), countsDown: true) {
                    EmptyView()
                } currentValueLabel: {
                    EmptyView()
                }
                .progressViewStyle(.circular)
                .tint(.token(Tokens.Colors.accent))
                .frame(width: 18, height: 18)
            }
        }
    }

    // 6자리는 3+3, 8자리는 4+4로 나눠 읽기 쉽게 한다.
    static func grouped(_ code: String) -> String {
        guard code.count >= 6, code.count.isMultiple(of: 2) else { return code }
        let half = code.index(code.startIndex, offsetBy: code.count / 2)
        return "\(code[..<half]) \(code[half...])"
    }
}
