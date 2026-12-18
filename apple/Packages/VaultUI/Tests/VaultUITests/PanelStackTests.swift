#if os(macOS)
import CoreGraphics
import Testing

@testable import VaultUI

@MainActor
@Test func stacksPanelsDownFromTheTopRight() {
    let screen = CGRect(x: 0, y: 0, width: 1000, height: 800)
    let size = CGSize(width: 408, height: 200)
    let frames = PanelStack.frames(for: [size, size], in: screen)
    let room = PanelStack.shadowRoom
    #expect(frames[0].maxX - room == screen.maxX - PanelStack.margin)
    #expect(frames[0].maxY - room == screen.maxY - PanelStack.margin)
    let firstCardBottom = frames[0].minY + room
    let secondCardTop = frames[1].maxY - room
    #expect(firstCardBottom - secondCardTop == PanelStack.gap)
}
#endif
