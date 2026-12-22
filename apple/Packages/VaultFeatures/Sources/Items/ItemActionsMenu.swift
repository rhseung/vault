import SwiftUI
import VaultKit
import VaultUI

struct ItemActionsMenu: View {
    let model: ItemsModel
    let trashed: Bool
    var login = false
    @State private var confirmingPurge = false
    @State private var history: ItemDetail.Field?

    var body: some View {
        Menu {
            #if os(macOS)
            if login && !trashed {
                Button("화면에서 QR 찾기") { model.findCodesOnScreen(for: model.selection) }
                Divider()
            }
            #endif
            if let field = model.historyField, !trashed {
                Button("\(field.label) 기록") {
                    model.reauthenticated(field, "\(field.label) 기록 보기") { _ in history = field }
                }
                Divider()
            }
            if trashed {
                Button("복원") { model.restore() }
                Button("영구 삭제…", role: .destructive) { confirmingPurge = true }
            } else {
                Button("복제") { Task { await model.duplicate() } }
                Button(model.isArchived ? "보관함에서 꺼내기" : "보관") { model.archive(!model.isArchived) }
                if !model.vaults.isEmpty {
                    Menu("금고 옮기기") {
                        if model.vault != nil {
                            Button("개인") { Task { await model.move(to: nil) } }
                        }
                        ForEach(model.vaults.filter { $0.id != model.vault }) { choice in
                            Button(choice.name) { Task { await model.move(to: choice.id) } }
                        }
                    }
                }
                #if os(macOS)
                Button("파일 첨부…") { Task { await model.chooseFiles() } }
                #endif
                Divider()
                Button("휴지통으로 옮기기", role: .destructive) { model.trash() }
            }
        } label: {
            Image(systemName: "ellipsis")
                .accessibilityLabel("더 보기")
        }
        .menuStyle(.button)
        .menuIndicator(.hidden)
        .buttonStyle(.icon)
        .fixedSize()
        .confirmationDialog("이 항목을 영구 삭제할까요?", isPresented: $confirmingPurge) {
            Button("영구 삭제", role: .destructive) { model.purge() }
        }
        #if os(macOS)
        .sheet(item: $history) { field in
            FieldHistorySheet(model: model, field: field) { history = nil }
        }
        #endif
    }
}
