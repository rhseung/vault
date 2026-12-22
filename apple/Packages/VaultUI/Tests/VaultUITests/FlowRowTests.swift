#if os(macOS)
import AppKit
import SwiftUI
import Testing
import VaultUI

@MainActor
private func size(_ view: some View, width: Double) -> CGSize {
    NSHostingController(rootView: view).sizeThatFits(in: CGSize(width: width, height: .infinity))
}

@MainActor
@Test func flowRowWrapsInsteadOfOverflowing() {
    let row = FlowRow(spacing: 10) {
        ForEach(0..<4, id: \.self) { _ in Color.red.frame(width: 50, height: 20) }
    }
    #expect(size(row, width: 230) == CGSize(width: 230, height: 20))
    #expect(size(row, width: 229) == CGSize(width: 170, height: 50))
    #expect(size(row, width: 50) == CGSize(width: 50, height: 110))
}

@MainActor
@Test func emptyGroupsDrawNothing() {
    #expect(size(FieldGroup("제목") {}, width: 300).height == 0)
    #expect(size(ListSurface {}, width: 300).height == 0)
}
#endif
