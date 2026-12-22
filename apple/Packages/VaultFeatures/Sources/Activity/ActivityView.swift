#if os(macOS)
import SwiftUI
import VaultUI

// 누가 언제 무엇을 썼는지. 맨 위에 지금 살아 있는 에이전트 세션(grant)을 두고 바로 끊을 수 있게 한다.
public struct ActivityView: View {
    private let model: ActivityModel
    private let staticRendering: Bool

    public init(model: ActivityModel, staticRendering: Bool = false) {
        self.model = model
        self.staticRendering = staticRendering
    }

    public var body: some View {
        PaneScroll(scrolls: !staticRendering) { content }
            .frame(minWidth: 420, minHeight: 360, alignment: .top)
            .background(.token(Tokens.Colors.background))
            .task {
                guard !staticRendering else { return }
                model.refresh()
            }
    }

    private var content: some View {
        VStack(alignment: .leading, spacing: Tokens.Space.sectionGap) {
            if !model.grants.isEmpty {
                FieldGroup("세션") {
                    ForEach(model.grants) { grant in
                        FieldRow(grant.agent) {
                            Text(Self.remaining(grant))
                                .foregroundStyle(.token(Tokens.Colors.accentText))
                        } actions: {
                            Button("끊기") { model.revoke(grant) }
                                .buttonStyle(.capsule(.destructive))
                        }
                    }
                }
            }
            if model.grants.isEmpty && model.days.isEmpty {
                FieldGroup {
                    FieldRow("활동 기록") {
                        Text("없음").foregroundStyle(.token(Tokens.Colors.textSecondary))
                    }
                }
            }
            ForEach(model.days) { day in
                FieldGroup(day.id.formatted(.dateTime.month().day().weekday().locale(Locale(identifier: "ko_KR")))) {
                    ForEach(day.entries) { entry in
                        ActivityRow(entry: entry)
                    }
                }
            }
        }
        .padding(Tokens.Space.sectionGap)
    }

    static func remaining(_ grant: ActiveGrant) -> String {
        guard let expires = grant.expires else { return "끊을 때까지" }
        let hours = max(0, expires.timeIntervalSinceNow) / 3600
        if hours >= 48 { return "\(Int(hours / 24))일" }
        if hours >= 1 { return "\(Int(hours))시간" }
        return "\(max(1, Int(hours * 60)))분"
    }
}

struct ActivityRow: View {
    let entry: ActivityEntry

    var body: some View {
        HStack(spacing: Tokens.Space.rowTrailing) {
            HStack(alignment: .firstTextBaseline, spacing: Tokens.Space.rowLeading) {
                Text(entry.at.formatted(.dateTime.hour(.twoDigits(amPM: .omitted)).minute(.twoDigits)))
                    .tokenFont(Tokens.Fonts.secondary)
                    .monospacedDigit()
                    .foregroundStyle(.token(Tokens.Colors.textTertiary))
                    .frame(width: 40, alignment: .leading)
                VStack(alignment: .leading, spacing: Tokens.Space.rowLabelGap) {
                    Text(entry.agent ?? "나")
                        .tokenFont(Tokens.Fonts.label)
                        .foregroundStyle(.token(Tokens.Colors.textTertiary))
                    HStack(spacing: Tokens.Space.groupGap) {
                        Text(verbatim: entry.op)
                            .tokenFont(Tokens.Fonts.code)
                            .foregroundStyle(.token(Tokens.Colors.text))
                        Text(entry.subject)
                            .tokenFont(Tokens.Fonts.body)
                            .foregroundStyle(.token(Tokens.Colors.textSecondary))
                    }
                    .lineLimit(1)
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            if entry.outcome != "ok" {
                Text(Self.outcomeTitle(entry.outcome))
                    .capsule(entry.outcome == "denied" ? .destructive : .warning)
            }
        }
        .padding(.leading, Tokens.Space.rowLeading)
        .padding(.trailing, Tokens.Space.rowTrailing)
        .padding(.vertical, Tokens.Space.rowVertical)
        .accessibilityElement(children: .combine)
    }

    static func outcomeTitle(_ outcome: String) -> String {
        switch outcome {
        case "denied": "거절"
        case "approval_required": "승인 대기"
        case "locked": "잠김"
        case "not_found": "없음"
        case "invalid": "잘못된 요청"
        default: "오류"
        }
    }
}
#endif
