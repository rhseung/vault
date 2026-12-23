import SwiftUI

extension View {
    func failureAlert(_ model: ItemsModel) -> some View {
        alert(model.failure ?? "", isPresented: Binding(get: { model.failure != nil }, set: { if !$0 { model.failure = nil } })) {
            Button("확인", role: .cancel) {}
        }
    }
}
