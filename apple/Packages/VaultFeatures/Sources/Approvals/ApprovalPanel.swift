#if os(macOS)
import SwiftUI
import VaultUI

struct ApprovalPanel: View {
    let request: ApprovalRequest
    let model: ApprovalsModel?
    var staticRendering = false
    @State private var scope = ApprovalScope.once
    @State private var value = ""

    var body: some View {
        PanelCard(request.title, subtitle: request.agent, primary: primary, secondary: PanelAction("거절") { model?.deny(request) }) {
            FieldGroup {
                ForEach(request.rows, id: \.self) { row in
                    FieldRow(row.label) {
                        // 줄여 보이면 명령의 뒷부분을 모르고 허용하게 된다.
                        Text(row.value).lineLimit(8)
                    }
                }
                if request.kind == .access || request.kind == .grant {
                    FieldRow("기간") { ScopeBar(selection: $scope) }
                }
                if request.kind == .secret {
                    FieldRow("값") {
                        if staticRendering {
                            Text(String(repeating: "•", count: 10))
                        } else {
                            SecureField("", text: $value)
                                .textFieldStyle(.plain)
                                .onSubmit { Task { await model?.save(request, value: value) } }
                        }
                    }
                }
            }
        }
    }

    private var primary: PanelAction {
        if request.kind == .secret {
            return PanelAction("저장", systemImage: "touchid") {
                Task { await model?.save(request, value: value) }
            }
        }
        return PanelAction("허용", systemImage: "touchid") {
            Task { await model?.approve(request, scope: scope) }
        }
    }
}
#endif
