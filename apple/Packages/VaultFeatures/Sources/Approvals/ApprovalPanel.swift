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
                    FieldRow(row.label) { Text(row.value) }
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

struct ScopeBar: View {
    @Binding var selection: ApprovalScope

    var body: some View {
        HStack(spacing: 2) {
            ForEach(ApprovalScope.allCases, id: \.self) { scope in
                Button {
                    selection = scope
                } label: {
                    Text(scope.title)
                        .tokenFont(selection == scope ? Tokens.Fonts.bodyStrong : Tokens.Fonts.body)
                        .foregroundStyle(.token(selection == scope ? Tokens.Colors.text : Tokens.Colors.textSecondary))
                        .padding(.horizontal, Tokens.Space.grid * 2.5)
                        .frame(height: 22)
                        .background(
                            selection == scope ? AnyShapeStyle(.token(Tokens.Colors.card)) : AnyShapeStyle(.clear),
                            in: Capsule()
                        )
                        .contentShape(Capsule())
                }
                .buttonStyle(.plain)
                .accessibilityAddTraits(selection == scope ? .isSelected : [])
            }
        }
        .padding(2)
        .background(.token(Tokens.Colors.fill), in: Capsule())
    }
}
#endif
