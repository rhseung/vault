import SwiftUI
import VaultUI
import WatchLink
import WidgetKit

@main
struct VaultWatchWidgets: WidgetBundle {
    var body: some Widget {
        CodeComplication()
    }
}

struct CodeEntry: TimelineEntry {
    let date: Date
    let title: String?
    let code: String?
    let period: Int
    let remaining: Int
}

// 첫 번째 즐겨찾기 2FA 하나를 보인다. 코드는 주기마다 바뀌므로 다음 몇 분치 항목을 미리 만들어 둔다.
struct CodeProvider: TimelineProvider {
    private static let horizon = 20

    func placeholder(in context: Context) -> CodeEntry {
        CodeEntry(date: .now, title: "GitHub", code: "123456", period: 30, remaining: 30)
    }

    func getSnapshot(in context: Context, completion: @escaping (CodeEntry) -> Void) {
        completion(context.isPreview ? placeholder(in: context) : Self.entries(from: .now).first ?? Self.empty)
    }

    func getTimeline(in context: Context, completion: @escaping (Timeline<CodeEntry>) -> Void) {
        let entries = Self.entries(from: .now)
        completion(Timeline(entries: entries.isEmpty ? [Self.empty] : entries, policy: .atEnd))
    }

    private static let empty = CodeEntry(date: .now, title: nil, code: nil, period: 30, remaining: 0)

    private static func entries(from start: Date) -> [CodeEntry] {
        guard let first = WatchStore().load().codes.first, let totp = Totp(uri: first.uri) else { return [] }
        let boundary = start.addingTimeInterval(TimeInterval(totp.remaining(at: start) - totp.period))
        return (0..<horizon).map { step in
            let date = step == 0 ? start : boundary.addingTimeInterval(TimeInterval(step * totp.period))
            return CodeEntry(
                date: date,
                title: first.title,
                code: totp.code(at: date),
                period: totp.period,
                remaining: totp.remaining(at: date)
            )
        }
    }
}

struct CodeComplication: Widget {
    var body: some WidgetConfiguration {
        StaticConfiguration(kind: "code", provider: CodeProvider()) { entry in
            CodeComplicationView(entry: entry)
                .containerBackground(.clear, for: .widget)
        }
        .configurationDisplayName("인증 코드")
        .supportedFamilies([.accessoryRectangular, .accessoryInline, .accessoryCircular])
    }
}

struct CodeComplicationView: View {
    let entry: CodeEntry
    @Environment(\.widgetFamily) private var family

    var body: some View {
        if let code = entry.code {
            switch family {
            case .accessoryInline:
                Text(OneTimeCodeFormat.grouped(code))
                    .monospacedDigit()
            case .accessoryCircular:
                ProgressView(
                    timerInterval: entry.date.addingTimeInterval(TimeInterval(entry.remaining - entry.period))...entry.date
                        .addingTimeInterval(TimeInterval(entry.remaining)),
                    countsDown: true
                ) {
                    EmptyView()
                } currentValueLabel: {
                    Text(code)
                        .monospacedDigit()
                        .minimumScaleFactor(0.4)
                }
                .progressViewStyle(.circular)
            default:
                VStack(alignment: .leading, spacing: 0) {
                    Text(entry.title ?? "")
                        .font(.headline)
                        .widgetAccentable()
                        .lineLimit(1)
                    Text(OneTimeCodeFormat.grouped(code))
                        .font(.title2)
                        .monospacedDigit()
                    ProgressView(
                        timerInterval: entry.date.addingTimeInterval(TimeInterval(entry.remaining - entry.period))...entry.date
                            .addingTimeInterval(TimeInterval(entry.remaining)),
                        countsDown: true
                    ) {
                        EmptyView()
                    } currentValueLabel: {
                        EmptyView()
                    }
                }
            }
        } else {
            Image(systemName: "lock.fill")
                .accessibilityLabel("Vault")
        }
    }
}
