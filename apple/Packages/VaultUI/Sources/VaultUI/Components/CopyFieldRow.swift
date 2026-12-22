#if !os(watchOS)
import SwiftUI

public struct CopyFieldRow<Menu: View>: View {
    private let label: String
    private let value: String
    private let concealed: Bool
    private let multiline: Bool
    private let copy: @MainActor () -> Void
    private let menu: Menu

    @State private var revealed: Bool
    @State private var copied = false
    @State private var resetTask: Task<Void, Never>?

    public init(
        _ label: String,
        value: String,
        concealed: Bool = false,
        revealed: Bool = false,
        multiline: Bool = false,
        copy: @escaping @MainActor () -> Void,
        @ViewBuilder menu: () -> Menu
    ) {
        self.label = label
        self.value = value
        self.concealed = concealed
        self.multiline = multiline
        self.copy = copy
        self.menu = menu()
        _revealed = State(initialValue: revealed)
    }

    public var body: some View {
        FieldRow(copied ? "복사됨" : label, highlighted: copied) {
            Text(concealed && !revealed ? Self.mask(value) : value)
                .lineLimit(multiline ? nil : 1)
        } actions: {
            if concealed {
                Button {
                    revealed.toggle()
                } label: {
                    Image(systemName: revealed ? "eye.slash" : "eye")
                }
                .buttonStyle(.icon)
                .accessibilityLabel(revealed ? "가리기" : "보기")
            }
        }
        .contentShape(Rectangle())
        .onTapGesture(perform: perform)
        .modifier(RowMenu(menu: menu))
        .focusable()
        .focusedValue(\.vaultCopy, CopyAction { _ in perform() })
        .accessibilityAddTraits(.isButton)
        .accessibilityAction(named: "복사", perform)
    }

    static func mask(_: String) -> String {
        // 가린 값의 길이도 드러나지 않게 늘 같은 개수로 가린다.
        String(repeating: "•", count: 10)
    }

    private func perform() {
        copy()
        copied = true
        resetTask?.cancel()
        resetTask = Task { @MainActor in
            try? await Task.sleep(for: .seconds(1.2))
            guard !Task.isCancelled else { return }
            copied = false
        }
    }
}

extension CopyFieldRow where Menu == EmptyView {
    public init(
        _ label: String,
        value: String,
        concealed: Bool = false,
        revealed: Bool = false,
        multiline: Bool = false,
        copy: @escaping @MainActor () -> Void
    ) {
        self.init(label, value: value, concealed: concealed, revealed: revealed, multiline: multiline, copy: copy) { EmptyView() }
    }
}

private struct RowMenu<Menu: View>: ViewModifier {
    let menu: Menu

    func body(content: Content) -> some View {
        #if os(watchOS)
        content
        #else
        content.contextMenu { menu }
        #endif
    }
}
#endif
