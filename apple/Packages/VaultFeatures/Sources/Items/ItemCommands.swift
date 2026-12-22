#if os(macOS)
import SwiftUI

public struct ItemCommands: Commands {
    @Bindable var model: ItemsModel
    @AppStorage(ItemsModel.favoritesFirstKey) private var favoritesFirst = false

    public init(model: ItemsModel) {
        self.model = model
    }

    public var body: some Commands {
        CommandGroup(after: .pasteboard) {
            Divider()
            Button("복제") { Task { await model.duplicate() } }
                .keyboardShortcut("d", modifiers: .command)
                .disabled(model.detail == nil || model.isEditing)
            Button(model.isArchived ? "보관함에서 꺼내기" : "보관") { model.archive(!model.isArchived) }
                .disabled(model.detail == nil || model.detail?.trashedMs != nil)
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
#endif
