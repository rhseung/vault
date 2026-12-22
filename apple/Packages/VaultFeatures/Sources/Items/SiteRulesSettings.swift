import SwiftUI
import VaultKit
import VaultUI

struct SiteRuleEntry: Decodable, Identifiable, Equatable {
    let host: String
    let signature: String
    let fill: String
    let kind: String?
    let item: String?
    let field: String?

    var id: String { host + "\n" + signature }
}

extension ItemsModel {
    func siteRules() -> (rules: [SiteRuleEntry], neverSave: [String]) {
        struct Output: Decodable {
            let rules: [SiteRuleEntry]
            let neverSave: [String]?
        }
        guard let result = try? personal.engine.run("autofill.rules", input: RulesInput()),
            let output = try? decoder.decode(Output.self, from: result.output)
        else { return ([], []) }
        return (output.rules, output.neverSave ?? [])
    }

    var autosubmit: Bool {
        struct Output: Decodable { let autosubmit: Bool }
        guard let result = try? personal.engine.run("autofill.preferences", input: RulesInput()) else { return true }
        return (try? decoder.decode(Output.self, from: result.output).autosubmit) ?? true
    }

    func setAutosubmit(_ on: Bool) {
        perform {
            let result = try personal.engine.run("autofill.set-preferences", input: PreferencesInput(autosubmit: on))
            personal.record(result.effects)
        }
    }

    func allowSaving(on host: String) {
        perform {
            let result = try personal.engine.run("autofill.never-save", input: NeverSaveInput(host: host, never: false))
            personal.record(result.effects)
        }
    }

    func forget(_ rule: SiteRuleEntry?, host: String) {
        perform {
            let result = try personal.engine.run("autofill.forget", input: ForgetInput(host: host, signature: rule?.signature))
            personal.record(result.effects)
        }
    }

    func ruleTarget(_ rule: SiteRuleEntry) -> String {
        switch rule.fill {
        case "never": return "채우지 않음"
        case "kind": return VaultEngine.fillKindName(rule.kind ?? "")
        default:
            let title = rule.item.flatMap { summaries[$0]?.title } ?? "지운 항목"
            return "\(title)의 \(rule.field ?? "")"
        }
    }
}

private struct RulesInput: Encodable {}

private struct PreferencesInput: Encodable {
    let autosubmit: Bool
}

private struct NeverSaveInput: Encodable {
    let host: String
    let never: Bool
}

private struct ForgetInput: Encodable {
    let host: String
    let signature: String?
}

public struct SiteRulesSettings: View {
    private let model: ItemsModel
    @State private var rules: [SiteRuleEntry] = []
    @State private var neverSave: [String] = []
    @State private var autosubmit = true

    public init(model: ItemsModel) {
        self.model = model
    }

    public var body: some View {
        SiteRulesList(
            rules: rules,
            neverSave: neverSave,
            autosubmit: Binding(
                get: { autosubmit },
                set: {
                    model.setAutosubmit($0)
                    autosubmit = model.autosubmit
                }
            ),
            target: model.ruleTarget,
            forget: { rule, host in
                model.forget(rule, host: host)
                reload()
            },
            allowSaving: { host in
                model.allowSaving(on: host)
                reload()
            }
        )
        .task { reload() }
    }

    private func reload() {
        (rules, neverSave) = model.siteRules()
        autosubmit = model.autosubmit
    }
}

struct SiteRulesList: View {
    let rules: [SiteRuleEntry]
    var neverSave: [String] = []
    var autosubmit: Binding<Bool> = .constant(true)
    let target: (SiteRuleEntry) -> String
    let forget: (SiteRuleEntry?, String) -> Void
    var allowSaving: (String) -> Void = { _ in }

    var body: some View {
        let hosts = Dictionary(grouping: rules, by: \.host).sorted { $0.key < $1.key }
        PaneScroll {
            VStack(alignment: .leading, spacing: Tokens.Space.sectionGap) {
                FieldGroup {
                    FieldRow("로그인을 채운 뒤", text: "로그인 버튼 누르기") {
                        Toggle("로그인을 채운 뒤 제출", isOn: autosubmit)
                            .labelsHidden()
                            .toggleStyle(.vaultSwitch)
                    }
                }
                if !neverSave.isEmpty {
                    FieldGroup("저장 안 하는 사이트") {
                        ForEach(neverSave, id: \.self) { host in
                            FieldRow("사이트", text: host) {
                                Button("다시 묻기") { allowSaving(host) }
                                    .buttonStyle(.capsule(.plain))
                            }
                        }
                    }
                }
                if hosts.isEmpty {
                    FieldGroup {
                        FieldRow("배운 칸", text: "없음") {}
                    }
                }
                ForEach(hosts, id: \.key) { host, entries in
                    FieldGroup(host) {
                        ForEach(entries) { rule in
                            FieldRow(target(rule), text: rule.signature) {
                                Button("잊기") { forget(rule, host) }
                                    .buttonStyle(.capsule(.plain))
                            }
                        }
                    }
                }
            }
            .padding(Tokens.Space.sectionGap)
        }
        .frame(width: 420, height: 420)
    }
}
