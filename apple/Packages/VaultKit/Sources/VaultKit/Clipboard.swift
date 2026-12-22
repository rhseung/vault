import Foundation

#if os(macOS)
import AppKit
#elseif os(iOS)
import UIKit
import UniformTypeIdentifiers
#endif

@MainActor
public final class Clipboard {
    public static let shared = Clipboard()
    nonisolated public static let concealedLifetime: Duration = .seconds(90)
    // 설정에서 고른 초. 0이면 지우지 않는다.
    nonisolated public static let clearAfterKey = "clipboardClearSeconds"

    private let fixedLifetime: Duration?
    private var lifetime: Duration? {
        if let fixedLifetime { return fixedLifetime }
        guard let seconds = UserDefaults.standard.object(forKey: Self.clearAfterKey) as? Int else { return Self.concealedLifetime }
        return seconds > 0 ? .seconds(seconds) : nil
    }
    private var clearTask: Task<Void, Never>?

    #if os(macOS)
    // 클립보드 기록 앱(nspasteboard.org 규약)이 이 표시가 붙은 값을 저장하지 않는다.
    nonisolated public static let concealedType = NSPasteboard.PasteboardType("org.nspasteboard.ConcealedType")
    private let board: NSPasteboard

    public init(board: NSPasteboard = .general, lifetime: Duration? = nil) {
        self.board = board
        self.fixedLifetime = lifetime
    }
    #else
    public init(lifetime: Duration? = nil) {
        self.fixedLifetime = lifetime
    }
    #endif

    public func copy(_ text: String, concealed: Bool) {
        clearTask?.cancel()
        clearTask = nil
        #if os(macOS)
        board.clearContents()
        let item = NSPasteboardItem()
        item.setString(text, forType: .string)
        if concealed {
            item.setData(Data(), forType: Self.concealedType)
        }
        board.writeObjects([item])
        guard concealed, let lifetime else { return }
        let written = board.changeCount
        clearTask = Task { [weak self] in
            try? await Task.sleep(for: lifetime)
            guard !Task.isCancelled, let self else { return }
            // 그 사이 사용자가 다른 것을 복사했으면 건드리지 않는다.
            if self.board.changeCount == written {
                self.board.clearContents()
            }
        }
        #elseif os(iOS)
        let item = [UTType.utf8PlainText.identifier: text]
        if concealed, let lifetime {
            let seconds = Double(lifetime.components.seconds)
            UIPasteboard.general.setItems(
                [item],
                options: [.expirationDate: Date.now.addingTimeInterval(seconds), .localOnly: true]
            )
        } else if concealed {
            UIPasteboard.general.setItems([item], options: [.localOnly: true])
        } else {
            UIPasteboard.general.setItems([item])
        }
        #endif
    }
}
