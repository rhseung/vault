import SwiftUI
import VaultKit
import VaultUI

struct SecurityView: View {
    @Bindable var model: ItemsModel
    let staticRendering: Bool

    private static let stats: [(HealthReport.Problem, String)] = [
        (.breached, "유출"),
        (.reused, "재사용"),
        (.weak, "약함"),
        (.twoFactor, "2FA 가능"),
    ]

    var body: some View {
        VStack(spacing: 0) {
            HStack {
                Spacer()
                Button {
                    Task { await model.checkBreaches() }
                } label: {
                    Label("다시 검사", systemImage: "arrow.clockwise")
                }
                .buttonStyle(.capsule())
                .disabled(model.checkingBreaches)
            }
            .padding(.horizontal, Tokens.Space.rowLeading)
            .frame(height: Tokens.Space.toolbar)
            PaneScroll(scrolls: !staticRendering) { content }
        }
        .task {
            guard !staticRendering else { return }
            await model.checkBreaches()
        }
    }

    private var content: some View {
        VStack(alignment: .leading, spacing: Tokens.Space.sectionGap) {
            Text("보안 점검")
                .tokenFont(Tokens.Fonts.title)
                .foregroundStyle(.token(Tokens.Colors.text))
            HStack(spacing: Tokens.Space.grid * 2.5) {
                ForEach(Self.stats, id: \.0) { problem, title in
                    StatCard(title: title, number: model.health.count(problem), tint: Self.tint(problem))
                }
            }
            let findings = model.health.findings
            if !findings.isEmpty {
                ListSurface {
                    ForEach(findings) { finding in
                        row(finding.issue)
                    }
                }
            }
        }
        .padding(.horizontal, Tokens.Space.sectionGap + 2)
        .padding(.bottom, Tokens.Space.sectionGap)
    }

    private func row(_ issue: HealthReport.Issue) -> some View {
        let item = model.summary(issue.item)
        return ListRow(issue.title.isEmpty ? "제목 없음" : issue.title, subtitle: item?.subtitle) {
            ItemIcon(type: issue.type, title: issue.title, color: item?.color, site: item?.site, icon: item?.icon)
        } trailing: {
            HStack(spacing: Tokens.Space.grid * 2) {
                Text(Self.status(issue))
                    .tokenFont(Tokens.Fonts.label)
                    .foregroundStyle(.token(Self.tint(issue.problem)))
                    .lineLimit(1)
                Button(Self.action(issue.problem)) {
                    model.open(issue.item, editing: Self.edits(issue.problem))
                }
                .buttonStyle(.capsule())
            }
        }
    }

    private static let labels: [HealthReport.Problem: String] = [
        .breached: "유출됨",
        .siteBreach: "사이트 유출 뒤 그대로",
        .weak: "약함",
        .insecure: "http 주소",
        .expired: "만료됨",
        .expiring: "곧 만료",
        .twoFactor: "2FA 가능",
        .passkey: "패스키 가능",
    ]

    static func status(_ issue: HealthReport.Issue) -> String {
        switch issue.problem {
        case .reused: "\(issue.detail ?? "2")곳에서 씀"
        case .recoveryCodes: "코드 \(issue.detail ?? "0")개 남음"
        case .duplicate: "같은 계정 \(issue.detail ?? "2")개"
        default: labels[issue.problem] ?? ""
        }
    }

    static func action(_ problem: HealthReport.Problem) -> String {
        switch problem {
        case .breached, .siteBreach, .reused, .weak: "바꾸기"
        case .twoFactor: "켜기"
        case .expired, .expiring, .recoveryCodes, .insecure: "고치기"
        case .duplicate, .passkey: "보기"
        }
    }

    static func edits(_ problem: HealthReport.Problem) -> Bool {
        ![.recoveryCodes, .duplicate, .passkey].contains(problem)
    }

    static func tint(_ problem: HealthReport.Problem) -> Token.Color {
        switch problem {
        case .breached, .siteBreach, .expired: Tokens.Colors.danger
        case .reused, .weak, .recoveryCodes, .expiring, .insecure, .duplicate: Tokens.Colors.warning
        case .twoFactor, .passkey: Tokens.Colors.accentText
        }
    }
}

struct StatCard: View {
    let title: String
    let number: Int
    let tint: Token.Color

    var body: some View {
        VStack(alignment: .leading, spacing: Tokens.Space.grid) {
            Text("\(number)")
                .font(.system(size: 26, weight: .bold).monospacedDigit())
                .foregroundStyle(.token(number == 0 ? Tokens.Colors.textTertiary : tint))
            Text(title)
                .tokenFont(Tokens.Fonts.secondary)
                .foregroundStyle(.token(Tokens.Colors.textSecondary))
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.horizontal, Tokens.Space.rowLeading)
        .padding(.vertical, Tokens.Space.rowLeading - 2)
        .cardSurface()
        .accessibilityElement(children: .combine)
    }
}
