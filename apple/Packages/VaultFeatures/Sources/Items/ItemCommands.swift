#if os(macOS)
import SwiftUI

public struct ItemCommands: Commands {
    @Bindable var model: ItemsModel
    @FocusedValue(\.focusedItems) private var focused
    @AppStorage(ItemsModel.favoritesFirstKey) private var favoritesFirst = false

    public init(model: ItemsModel) {
        self.model = model
    }

    // 항목 창이 앞에 있으면 그 창의 항목에 한다.
    private var target: ItemsModel { focused ?? model }

    public var body: some Commands {
        CommandGroup(after: .pasteboard) {
            Divider()
            Button("복제") { Task { await target.duplicate() } }
                .keyboardShortcut("d", modifiers: .command)
                .disabled(target.detail == nil || target.isEditing)
            Button(target.isArchived ? "보관함에서 꺼내기" : "보관") { target.archive(!target.isArchived) }
                .disabled(target.detail == nil || target.detail?.trashedMs != nil)
        }
        CommandGroup(after: .toolbar) {
            Picker("정렬", selection: $model.sort) {
                ForEach(ItemSort.allCases, id: \.self) { sort in
                    Text(sort.title).tag(sort)
                }
            }
            Toggle("즐겨찾기 먼저", isOn: $favoritesFirst)
                .onChange(of: favoritesFirst) { model.reload() }
        }
    }
}

extension FocusedValues {
    @Entry var focusedItems: ItemsModel?
}
#endif
