#if os(macOS)
import AppKit
import SwiftUI

// 앱을 앞으로 가져오지 않고(nonactivating) 다른 앱 위에 뜬다. 키 입력은 받아 Return, Esc, 입력란이 동작한다.
final class FloatingPanel: NSPanel {
    init(content: NSView) {
        super.init(
            contentRect: .zero,
            styleMask: [.nonactivatingPanel, .borderless, .fullSizeContentView],
            backing: .buffered,
            defer: true
        )
        isFloatingPanel = true
        level = .floating
        collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .transient]
        hidesOnDeactivate = false
        isMovableByWindowBackground = true
        backgroundColor = .clear
        isOpaque = false
        hasShadow = false
        animationBehavior = .utilityWindow
        contentView = content
    }

    override var canBecomeKey: Bool { true }
    override var canBecomeMain: Bool { false }
}

// 요청이 여러 개면 화면 오른쪽 위부터 아래로 쌓는다. 새 요청이 맨 위에 오고 키 입력을 받는다.
@MainActor
public final class PanelStack {
    public static let shared = PanelStack()

    // 패널 창은 유리 그림자가 잘리지 않게 이만큼 더 크다.
    public static let shadowRoom: CGFloat = 40
    static let gap: CGFloat = 10
    static let margin: CGFloat = 12

    private var entries: [(id: String, panel: FloatingPanel)] = []

    public init() {}

    public var ids: [String] { entries.map(\.id) }

    public func present<Content: View>(id: String, @ViewBuilder content: () -> Content) {
        dismiss(id: id)
        let host = NSHostingView(rootView: content().padding(Self.shadowRoom))
        let panel = FloatingPanel(content: host)
        panel.setContentSize(host.fittingSize)
        entries.insert((id, panel), at: 0)
        layout()
        panel.orderFrontRegardless()
        panel.makeKey()
    }

    public func dismiss(id: String) {
        guard let index = entries.firstIndex(where: { $0.id == id }) else { return }
        entries[index].panel.orderOut(nil)
        entries.remove(at: index)
        layout()
        entries.first?.panel.makeKey()
    }

    private func layout() {
        guard let screen = NSScreen.main else { return }
        let frames = Self.frames(for: entries.map(\.panel.frame.size), in: screen.visibleFrame)
        for (entry, frame) in zip(entries, frames) {
            entry.panel.setFrame(frame, display: true)
        }
    }

    static func frames(for sizes: [CGSize], in screen: CGRect) -> [CGRect] {
        var top = screen.maxY - margin + shadowRoom
        return sizes.map { size in
            let frame = CGRect(
                x: screen.maxX - margin + shadowRoom - size.width,
                y: top - size.height,
                width: size.width,
                height: size.height
            )
            top = frame.minY + 2 * shadowRoom - gap
            return frame
        }
    }
}
#endif
