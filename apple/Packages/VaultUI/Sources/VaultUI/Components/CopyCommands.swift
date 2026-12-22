#if os(macOS)
import AppKit
import SwiftUI

// 편집 메뉴의 복사를 바꿔 단다. 필드 행이나 아이템이 포커스돼 있으면
// Vault 복사(숨김 표시, 90초 뒤 지우기)를 쓰고, 글 입력란이면 시스템 동작을 그대로 보낸다.
public struct VaultCopyCommands: Commands {
    @FocusedValue(\.vaultCopy) private var copy
    @FocusedValue(\.vaultItemCopy) private var item

    public init() {}

    public var body: some Commands {
        CommandGroup(replacing: .pasteboard) {
            Button("오려두기") { send(#selector(NSText.cut(_:))) }
                .keyboardShortcut("x")
            Button("복사하기") { copySelection() }
                .keyboardShortcut("c")
            Button("붙여넣기") { send(#selector(NSText.paste(_:))) }
                .keyboardShortcut("v")
            Button("전체 선택") { send(#selector(NSText.selectAll(_:))) }
                .keyboardShortcut("a")
            Divider()
            Button("아이디 복사하기") { item?.perform(.username) }
                .keyboardShortcut("c", modifiers: [.command, .shift])
                .disabled(item?.targets.contains(.username) != true)
            Button("일회용 코드 복사하기") { item?.perform(.oneTimeCode) }
                .keyboardShortcut("c", modifiers: [.command, .option])
                .disabled(item?.targets.contains(.oneTimeCode) != true)
        }
    }

    // 검색처럼 글 입력란이 포커스면 그 글을 복사해야 하므로 항목 복사보다 먼저 본다.
    @MainActor
    private func copySelection() {
        if NSApp.keyWindow?.firstResponder is NSText {
            send(#selector(NSText.copy(_:)))
        } else if let copy {
            copy.perform(.selection)
        } else if let item, item.targets.contains(.selection) {
            item.perform(.selection)
        } else {
            send(#selector(NSText.copy(_:)))
        }
    }

    @MainActor
    private func send(_ action: Selector) {
        NSApp.sendAction(action, to: nil, from: nil)
    }
}
#endif
