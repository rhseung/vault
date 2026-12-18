import SwiftUI

// 로고를 작게 줄이면 유리 질감이 뭉개지므로
// 입력 칸, 도구 막대, 메뉴 막대, 토스트에는 이 단색 기호를 쓴다.
public struct VaultGlyph: View {
    public init() {}

    public var body: some View {
        Canvas { context, size in
            let unit = min(size.width, size.height) / 24
            context.translateBy(x: (size.width - 24 * unit) / 2, y: (size.height - 24 * unit) / 2)

            var back = context
            back.opacity = 0.55
            back.translateBy(x: 12 * unit, y: 8 * unit)
            back.rotate(by: .degrees(-9))
            back.translateBy(x: -12 * unit, y: -8 * unit)
            back.stroke(
                Path(roundedRect: CGRect(x: 5 * unit, y: 3.6 * unit, width: 14 * unit, height: 9 * unit), cornerRadius: 2.6 * unit),
                with: .foreground,
                lineWidth: 1.7 * unit
            )

            var front = Path(
                roundedRect: CGRect(x: 2.5 * unit, y: 9 * unit, width: 19 * unit, height: 11.5 * unit),
                cornerRadius: 3.2 * unit
            )
            for x in [7.0, 10.6, 14.2] {
                front.addEllipse(in: CGRect(x: (x - 1.35) * unit, y: 13.4 * unit, width: 2.7 * unit, height: 2.7 * unit))
            }
            front.addRoundedRect(
                in: CGRect(x: 16.9 * unit, y: 12.2 * unit, width: 1.4 * unit, height: 5.1 * unit),
                cornerSize: CGSize(width: 0.7 * unit, height: 0.7 * unit)
            )
            context.fill(front, with: .foreground, style: FillStyle(eoFill: true))
        }
        .aspectRatio(1, contentMode: .fit)
        .accessibilityHidden(true)
    }
}
