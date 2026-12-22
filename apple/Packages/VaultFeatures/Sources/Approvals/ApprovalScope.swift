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
        SegmentBar(selection: $selection, options: ApprovalScope.allCases.map { ($0, $0.title) })
    }
}
