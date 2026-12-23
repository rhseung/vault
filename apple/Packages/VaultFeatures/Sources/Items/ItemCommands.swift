#if os(macOS)
import SwiftUI
import VaultKit

public struct ItemCommands: Commands {
    @Bindable var model: ItemsModel
    let lock: VaultLock
    @Environment(\.openWindow) private var openWindow
    @FocusedValue(\.focusedItems) private var focused
    @AppStorage(ItemsModel.favoritesFirstKey) private var favoritesFirst = false

    public init(model: ItemsModel, lock: VaultLock) {
        self.model = model
        self.lock = lock
    }

    // 항목 창이 앞에 있으면 그 창의 항목에 한다.
    private var target: ItemsModel { focused ?? model }

    public var body: some Commands {
        CommandGroup(replacing: .newItem) {
            Button("새 로그인") { create("login") }
                .keyboardShortcut("n", modifiers: .command)
                .disabled(!canCreate)
            Menu("새 항목") {
                ForEach(ItemsModel.newItemTypes, id: \.id) { type in
                    Button(type.name.ko) { create(type.id) }
                }
            }
            .disabled(!canCreate)
        }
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

    // 편집 중에 만들면 쓰던 값이 사라진다.
    private var canCreate: Bool { !lock.isLocked && !model.isEditing }

    private func create(_ type: String) {
        openWindow(id: "main")
        model.create(type: type, title: "")
    }
}

extension FocusedValues {
    @Entry var focusedItems: ItemsModel?
}
#endif
