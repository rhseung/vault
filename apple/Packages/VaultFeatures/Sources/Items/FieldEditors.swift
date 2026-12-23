import SwiftUI
import VaultKit
import VaultUI

struct EditableFieldRow: View {
    @Binding var field: FieldDraft
    let sections: [SectionDraft]
    let actions: FieldRowActions

    var body: some View {
        FieldEditorLayout {
            TextField("이름", text: $field.label)
            FieldValueEditor(field: $field)
                .frame(maxWidth: .infinity, alignment: .leading)
            FieldRowMenu(field: $field, sections: sections, actions: actions)
        }
        .textFieldStyle(.roundedBorder)
        .tokenFont(Tokens.Fonts.body)
        .padding(.leading, Tokens.Space.rowLeading)
        .padding(.trailing, Tokens.Space.rowTrailing)
        .padding(.vertical, Tokens.Space.rowVertical)
    }
}

// 창이 좁으면 값 칸이 몇 글자 너비로 눌리므로 이름과 메뉴를 윗줄로 올리고 값에 한 줄을 다 준다.
// HStack과 VStack을 바꿔 끼우면 창 크기를 바꾸는 동안 입력 중인 칸이 포커스를 잃어 한 레이아웃으로 둔다.
struct FieldEditorLayout: Layout {
    private static let label = 120.0
    private static let wide = 360.0
    private static let gap = Tokens.Space.grid * 2

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let width = proposal.replacingUnspecifiedDimensions(by: CGSize(width: Self.wide, height: 0)).width
        let frames = frames(subviews, width: width)
        return CGSize(width: width, height: frames.map(\.maxY).max() ?? 0)
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        for (subview, frame) in zip(subviews, frames(subviews, width: bounds.width)) {
            subview.place(at: CGPoint(x: bounds.minX + frame.minX, y: bounds.minY + frame.minY), proposal: ProposedViewSize(frame.size))
        }
    }

    // 자식은 이름, 값, 메뉴 순서다.
    private func frames(_ subviews: Subviews, width: Double) -> [CGRect] {
        guard subviews.count == 3 else { return [] }
        let menu = subviews[2].sizeThatFits(.unspecified)
        let wide = width >= Self.wide
        let label = wide ? Self.label : max(width - menu.width - Self.gap, 0)
        let value = wide ? max(width - label - menu.width - Self.gap * 2, 0) : width
        let labelHeight = subviews[0].sizeThatFits(ProposedViewSize(width: label, height: nil)).height
        let valueHeight = subviews[1].sizeThatFits(ProposedViewSize(width: value, height: nil)).height
        let top = max(labelHeight, menu.height)
        return [
            CGRect(x: 0, y: 0, width: label, height: labelHeight),
            CGRect(x: wide ? label + Self.gap : 0, y: wide ? 0 : top + Self.gap, width: value, height: valueHeight),
            CGRect(x: width - menu.width, y: 0, width: menu.width, height: menu.height),
        ]
    }
}

struct FieldRowActions {
    let move: (Int) -> Void
    let moveTo: (String?) -> Void
    let remove: () -> Void
}

private struct FieldRowMenu: View {
    @Binding var field: FieldDraft
    let sections: [SectionDraft]
    let actions: FieldRowActions

    var body: some View {
        Menu {
            Button("위로") { actions.move(-1) }
            Button("아래로") { actions.move(1) }
            Menu("섹션") {
                Button("섹션 밖") { actions.moveTo(nil) }
                    .disabled(field.section == nil)
                ForEach(sections) { section in
                    Button(section.label.isEmpty ? "이름 없는 섹션" : section.label) { actions.moveTo(section.id) }
                        .disabled(field.section == section.id)
                }
            }
            if field.custom && field.editor != .readOnly && field.editor != .paste {
                Menu("종류") {
                    ForEach(NewFieldKind.allCases) { kind in
                        Button(kind.title) {
                            field.kind = kind.rawValue
                            field.concealed = kind.concealed
                        }
                        .disabled(field.kind == kind.rawValue)
                    }
                }
            }
            if field.concealed {
                Toggle("볼 때 다시 확인", isOn: $field.reauth)
            }
            Divider()
            Button("칸 지우기", role: .destructive, action: actions.remove)
        } label: {
            Image(systemName: "ellipsis")
                .accessibilityLabel("칸 메뉴")
        }
        .menuStyle(.button)
        .menuIndicator(.hidden)
        .buttonStyle(.icon)
        .fixedSize()
    }
}

struct FieldValueEditor: View {
    @Binding var field: FieldDraft

    var body: some View {
        switch field.editor {
        case .line:
            TextField(placeholder, text: $field.value)
        case .concealed:
            HStack(spacing: Tokens.Space.grid) {
                SecureField(placeholder, text: $field.value)
                if field.kind == "password" || field.kind == "concealed" {
                    GeneratePasswordButton(value: $field.value)
                }
            }
        case .website:
            HStack(spacing: Tokens.Space.grid * 2) {
                TextField("https://", text: $field.value)
                URLMatchMenu(selection: $field.urlMatch, autosubmit: $field.autosubmit)
            }
        case .multiline:
            TextField("값", text: $field.value, axis: .vertical)
                .lineLimit(3...12)
        case .name:
            NameEditor(value: $field.value)
        case .address:
            AddressEditor(value: $field.value)
        case .paste:
            TextField(field.kind == "recovery-codes" ? "새 복구 코드 붙여넣기" : "KEY=값 붙여넣기", text: $field.value, axis: .vertical)
                .lineLimit(2...10)
        case .toggle:
            Toggle(field.label, isOn: Binding(get: { field.value == "true" }, set: { field.value = $0 ? "true" : "false" }))
                .labelsHidden()
        case .wifiSecurity:
            Picker(field.label, selection: $field.value) {
                if WiFiSecurity(rawValue: field.value) == nil { Text(field.value).tag(field.value) }
                ForEach(WiFiSecurity.allCases) { Text($0.title).tag($0.rawValue) }
            }
            .labelsHidden()
            .fixedSize()
        case .readOnly:
            Text(field.value)
                .foregroundStyle(.token(Tokens.Colors.textSecondary))
                .lineLimit(1)
        }
    }

    private var placeholder: String {
        switch field.kind {
        case "date": "2027-03-31"
        case "month-year": "03/27"
        case "email": "name@example.com"
        case "phone": "010-0000-0000"
        case "totp": "otpauth:// 또는 비밀 키"
        default: "값"
        }
    }
}

struct URLMatchMenu: View {
    @Binding var selection: URLMatch
    @Binding var autosubmit: AutoSubmit

    var body: some View {
        Menu {
            Picker("자동완성", selection: $selection) {
                ForEach(URLMatch.allCases) { Text($0.title).tag($0) }
            }
            .pickerStyle(.inline)
            Picker("채운 뒤", selection: $autosubmit) {
                ForEach(AutoSubmit.allCases) { Text($0.title).tag($0) }
            }
            .pickerStyle(.inline)
        } label: {
            Text(selection.title)
        }
        .menuStyle(.button)
        .menuIndicator(.hidden)
        .buttonStyle(.capsule(.plain))
        .fixedSize()
    }
}

// 이름과 주소 값은 코어가 JSON 객체로 둔다. 모르는 키도 그대로 돌려보내려고 사전으로 고친다.
enum JSONFields {
    static func decode(_ value: String) -> [String: String] {
        (try? JSONDecoder().decode([String: String].self, from: Data(value.utf8))) ?? [:]
    }

    static func encode(_ fields: [String: String]) -> String {
        let kept = fields.filter { !$0.value.isEmpty }
        guard !kept.isEmpty else { return "" }
        let encoder = JSONEncoder()
        encoder.outputFormatting = .sortedKeys
        return (try? encoder.encode(kept)).flatMap { String(bytes: $0, encoding: .utf8) } ?? ""
    }

    static func binding(_ value: Binding<String>, _ key: String) -> Binding<String> {
        Binding(
            get: { decode(value.wrappedValue)[key] ?? "" },
            set: { new in
                var fields = decode(value.wrappedValue)
                fields[key] = new
                value.wrappedValue = encode(fields)
            }
        )
    }
}

struct NameEditor: View {
    @Binding var value: String

    var body: some View {
        Grid(horizontalSpacing: Tokens.Space.grid * 2, verticalSpacing: Tokens.Space.grid * 2) {
            GridRow {
                TextField("성", text: JSONFields.binding($value, "family"))
                TextField("이름", text: JSONFields.binding($value, "given"))
            }
            GridRow {
                TextField("영문 성", text: JSONFields.binding($value, "familyLatin"))
                TextField("영문 이름", text: JSONFields.binding($value, "givenLatin"))
            }
        }
    }
}

struct AddressEditor: View {
    @Binding var value: String
    @State private var searching = false

    private var korean: Bool {
        let country = JSONFields.decode(value)["country"] ?? "KR"
        return country.isEmpty || country.uppercased() == "KR"
    }

    var body: some View {
        VStack(alignment: .leading, spacing: Tokens.Space.grid * 2) {
            FlowRow(spacing: Tokens.Space.grid * 2) {
                TextField("나라", text: country)
                    .frame(width: 56)
                TextField("우편번호", text: JSONFields.binding($value, "postalCode"))
                    .frame(width: 96)
                if korean {
                    Button("주소 검색") { searching = true }
                        .buttonStyle(.capsule(.plain))
                        .popover(isPresented: $searching, arrowEdge: .bottom) {
                            AddressSearchPanel(detail: JSONFields.decode(value)["detail"] ?? "") { picked in
                                searching = false
                                value = picked
                            }
                            .onGlass()
                        }
                }
            }
            if korean {
                TextField("도로명 주소", text: JSONFields.binding($value, "road"))
                TextField("상세 주소", text: JSONFields.binding($value, "detail"))
            } else {
                TextField("주소 1", text: JSONFields.binding($value, "line1"))
                TextField("주소 2", text: JSONFields.binding($value, "line2"))
                HStack(spacing: Tokens.Space.grid * 2) {
                    TextField("도시", text: JSONFields.binding($value, "city"))
                    TextField("지역", text: JSONFields.binding($value, "region"))
                }
            }
        }
    }

    private var country: Binding<String> {
        Binding(
            get: { JSONFields.decode(value)["country"] ?? "KR" },
            set: { JSONFields.binding($value, "country").wrappedValue = $0.uppercased() }
        )
    }
}

// 도로명주소 API는 승인키가 있어야 한다. 키는 시크릿이 아닌 공개 서비스 키라 이 기기 설정에 둔다.
struct AddressSearchPanel: View {
    let detail: String
    let pick: (String) -> Void
    @AppStorage("AddressSearchKey") private var key = ""
    @State private var keyword = ""
    @State private var matches: [AddressSearch.Match] = []
    @State private var failed = false

    var body: some View {
        VStack(alignment: .leading, spacing: Tokens.Space.grid * 2) {
            if key.isEmpty {
                TextField("도로명주소 API 승인키", text: $key)
            }
            TextField("도로명, 건물 이름, 지번", text: $keyword)
                .onSubmit { Task { await search() } }
            if failed {
                Text("찾지 못함").foregroundStyle(.token(Tokens.Colors.danger))
            }
            PaneScroll {
                VStack(alignment: .leading, spacing: 0) {
                    ForEach(matches, id: \.road) { match in
                        Button {
                            if let value = try? match.value(detail: detail) { pick(value) }
                        } label: {
                            VStack(alignment: .leading, spacing: 2) {
                                Text(match.road).tokenFont(Tokens.Fonts.bodyStrong)
                                Text(match.postalCode + "  " + match.jibun)
                                    .tokenFont(Tokens.Fonts.label)
                                    .foregroundStyle(.token(Tokens.Colors.textSecondary))
                            }
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .padding(.vertical, Tokens.Space.grid)
                            .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                    }
                }
            }
            .frame(maxHeight: 260)
        }
        .textFieldStyle(.roundedBorder)
        .padding(Tokens.Space.grid * 3)
        .frame(width: 360)
    }

    private func search() async {
        guard !key.isEmpty, !keyword.isEmpty else { return }
        do {
            matches = try await AddressSearch(key: key).search(keyword)
            failed = matches.isEmpty
        } catch {
            matches = []
            failed = true
        }
    }
}
