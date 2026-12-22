#if os(macOS)
import AppKit
import SwiftUI
import Testing
import VaultUI

// ImageRenderer는 스크롤과 입력란을 그리지 못해 그 안의 배치 버그를 놓친다. 창에 실제로 올려 앱과 같은 뷰를 찍는다.
@MainActor
func liveRender(
    _ view: some View,
    size: CGSize,
    scheme: ColorScheme,
    scale: CGFloat = 2,
    scrolled: Bool = false
) throws -> NSBitmapImageRep {
    _ = NSApplication.shared
    let host = NSHostingView(rootView: view.frame(width: size.width, height: size.height).environment(\.colorScheme, scheme))
    host.safeAreaRegions = []
    let window = NSWindow(contentRect: CGRect(origin: .zero, size: size), styleMask: .borderless, backing: .buffered, defer: false)
    window.isReleasedWhenClosed = false
    window.appearance = NSAppearance(named: scheme == .dark ? .darkAqua : .aqua)
    window.contentView = host
    window.setFrameOrigin(CGPoint(x: -10_000, y: -10_000))
    window.orderFrontRegardless()
    defer { window.close() }
    settle(host)
    if scrolled {
        scrollToEnd(host)
        settle(host)
    }
    let rep = try #require(
        NSBitmapImageRep(
            bitmapDataPlanes: nil,
            pixelsWide: Int(size.width * scale),
            pixelsHigh: Int(size.height * scale),
            bitsPerSample: 8,
            samplesPerPixel: 4,
            hasAlpha: true,
            isPlanar: false,
            colorSpaceName: .deviceRGB,
            bytesPerRow: 0,
            bitsPerPixel: 0
        )
    )
    rep.size = size
    host.cacheDisplay(in: host.bounds, to: rep)
    return rep
}

@MainActor
private func settle(_ host: NSView) {
    for _ in 0..<3 {
        host.layoutSubtreeIfNeeded()
        RunLoop.main.run(until: .now.addingTimeInterval(0.05))
    }
}

@MainActor
private func scrollToEnd(_ view: NSView) {
    if let scroll = view as? NSScrollView, let document = scroll.documentView {
        let clip = scroll.contentView
        let end = max(0, document.frame.height - clip.bounds.height)
        clip.scroll(to: CGPoint(x: 0, y: document.isFlipped ? end : 0))
        scroll.reflectScrolledClipView(clip)
    }
    view.subviews.forEach(scrollToEnd)
}

@MainActor
func writeLive(
    _ scene: String,
    size: CGSize,
    to folder: URL,
    schemes: [ColorScheme] = [.light, .dark],
    scrolled: Bool = false,
    view: () -> some View
) throws {
    for scheme in schemes {
        let png = try #require(
            liveRender(view(), size: size, scheme: scheme, scrolled: scrolled).representation(using: .png, properties: [:]))
        try png.write(to: folder.appendingPathComponent("\(scene)-\(scheme == .dark ? "dark" : "light").png"))
    }
}
#endif
