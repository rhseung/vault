import SwiftUI
import VaultKit
import VaultUI

public enum ApprovalScope: String, CaseIterable, Sendable {
    case once, hours8, days30

    var title: String {
        switch self {
        case .once: "이번만"
        case .hours8: "8시간"
        case .days30: "30일"
        }
    }

    var input: [String: JSONValue] {
        switch self {
        case .once: ["scope": .string("once")]
        case .hours8: ["scope": .string("grant"), "for": .string("8h")]
        case .days30: ["scope": .string("grant"), "for": .string("30d")]
        }
    }

    // 아이폰·워치의 답에 서명하는 범위와 기간. 맥의 daemon.decide와 같은 값이다.
    var remote: (scope: String, duration: String) {
        switch self {
        case .once: ("once", "")
        case .hours8: ("grant", "8h")
        case .days30: ("grant", "30d")
        }
    }
}

struct ScopeBar: View {
    @Binding var selection: ApprovalScope

    var body: some View {
        HStack(spacing: 2) {
            ForEach(ApprovalScope.allCases, id: \.self) { scope in
                Button {
                    selection = scope
                } label: {
                    Text(scope.title)
                        .tokenFont(selection == scope ? Tokens.Fonts.bodyStrong : Tokens.Fonts.body)
                        .foregroundStyle(.token(selection == scope ? Tokens.Colors.text : Tokens.Colors.textSecondary))
                        .padding(.horizontal, Tokens.Space.grid * 2.5)
                        .frame(height: 22)
                        .background(
                            selection == scope ? AnyShapeStyle(.token(Tokens.Colors.card)) : AnyShapeStyle(.clear),
                            in: Capsule()
                        )
                        .contentShape(Capsule())
                }
                .buttonStyle(.plain)
                .accessibilityAddTraits(selection == scope ? .isSelected : [])
            }
        }
        .padding(2)
        .background(.token(Tokens.Colors.fill), in: Capsule())
    }
}
