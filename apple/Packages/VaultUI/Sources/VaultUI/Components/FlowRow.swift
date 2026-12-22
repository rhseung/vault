import SwiftUI

// 한 줄에 다 들어가지 않으면 다음 줄로 넘긴다. 개수를 모르는 태그와 버튼 묶음에 쓴다.
public struct FlowRow: Layout {
    private let spacing: Double
    private let centered: Bool

    public init(spacing: Double = Tokens.Space.groupGap, centered: Bool = false) {
        self.spacing = spacing
        self.centered = centered
    }

    public func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let rows = rows(subviews, width: proposal.width ?? .infinity)
        return CGSize(
            width: rows.map(\.width).max() ?? 0,
            height: rows.map(\.height).reduce(0, +) + spacing * Double(max(rows.count - 1, 0))
        )
    }

    public func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        var y = bounds.minY
        for row in rows(subviews, width: bounds.width) {
            var x = bounds.minX + (centered ? (bounds.width - row.width) / 2 : 0)
            for index in row.indices {
                let size = size(subviews[index], width: bounds.width)
                subviews[index]
                    .place(
                        at: CGPoint(x: x, y: y + (row.height - size.height) / 2),
                        proposal: ProposedViewSize(size)
                    )
                x += size.width + spacing
            }
            y += row.height + spacing
        }
    }

    private struct Row {
        var indices: [Int] = []
        var width = 0.0
        var height = 0.0
    }

    private func size(_ subview: LayoutSubview, width: Double) -> CGSize {
        let ideal = subview.sizeThatFits(.unspecified)
        guard ideal.width > width else { return ideal }
        return subview.sizeThatFits(ProposedViewSize(width: width, height: nil))
    }

    private func rows(_ subviews: Subviews, width: Double) -> [Row] {
        var rows: [Row] = []
        for index in subviews.indices {
            let size = size(subviews[index], width: width)
            // 정확히 맞는 너비를 다시 제안받았을 때 반올림 때문에 줄이 바뀌지 않게 한다.
            if let last = rows.last, last.width + spacing + size.width <= width + 0.5 {
                rows[rows.count - 1].indices.append(index)
                rows[rows.count - 1].width += spacing + size.width
                rows[rows.count - 1].height = max(last.height, size.height)
            } else {
                rows.append(Row(indices: [index], width: size.width, height: size.height))
            }
        }
        return rows
    }
}
