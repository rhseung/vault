import SwiftUI
import VaultKit
import VaultUI

struct ItemDetailColumn: View {
    @Bindable var model: ItemsModel
    let staticRendering: Bool

    var body: some View {
        VStack(spacing: 0) {
            toolbar
                .padding(.horizontal, Tokens.Space.rowLeading)
                .frame(height: Tokens.Space.toolbar)
            if staticRendering {
                content
                Spacer(minLength: 0)
            } else {
                ScrollView { content }
            }
        }
    }

    @ViewBuilder private var content: some View {
        if model.isPickingMany {
            PickedItemsView(model: model)
                .padding(.horizontal, Tokens.Space.sectionGap)
        } else if model.draft != nil {
            ItemEditor(model: model)
                .padding(.horizontal, Tokens.Space.sectionGap)
                .padding(.bottom, Tokens.Space.sectionGap)
        } else if let detail = model.detail {
            ItemDetailView(model: model, detail: detail, staticRendering: staticRendering)
                .padding(.horizontal, Tokens.Space.sectionGap)
                .padding(.bottom, Tokens.Space.sectionGap)
                .dropDestination(for: URL.self) { urls, _ in
                    guard detail.trashedMs == nil else { return false }
                    Task { await model.attach(urls) }
                    return true
                }
        }
    }

    private var favoriteStyle: AnyShapeStyle {
        model.isFavorite
            ? AnyShapeStyle(SwiftUI.Color(Token.Color(light: "#F2A516", dark: "#F2A516")))
            : AnyShapeStyle(.token(Tokens.Colors.textSecondary))
    }

    @ViewBuilder private var toolbar: some View {
        HStack(spacing: Tokens.Space.grid * 2) {
            Spacer()
            if model.isEditing {
                Button("취소") { model.cancelEditing() }
                    .buttonStyle(.capsule())
                    .keyboardShortcut(.cancelAction)
                Button("저장") { model.saveEditing() }
                    .buttonStyle(.capsule(.primary))
                    .keyboardShortcut("s", modifiers: .command)
            } else if model.isPickingMany {
                EmptyView()
            } else if let detail = model.detail {
                if detail.trashedMs == nil {
                    Button {
                        model.toggleFavorite()
                    } label: {
                        Image(systemName: model.isFavorite ? "star.fill" : "star")
                            .foregroundStyle(favoriteStyle)
                    }
                    .buttonStyle(.capsule())
                    .accessibilityLabel(model.isFavorite ? "즐겨찾기 해제" : "즐겨찾기")
                    Button("편집") { model.beginEditing() }
                        .buttonStyle(.capsule())
                        .keyboardShortcut("e", modifiers: .command)
                } else {
                    Button("복원") { model.restore() }
                        .buttonStyle(.capsule())
                }
                if !staticRendering {
                    ItemActionsMenu(model: model, trashed: detail.trashedMs != nil)
                }
            }
        }
    }
}

struct ItemActionsMenu: View {
    let model: ItemsModel
    let trashed: Bool

    var body: some View {
        Menu {
            if trashed {
                Button("복원") { model.restore() }
                Button("영구 삭제", role: .destructive) { model.purge() }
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
    }
}

struct ItemDetailView: View {
    let model: ItemsModel
    let detail: ItemDetail
    var staticRendering = false

    var body: some View {
        VStack(alignment: .leading, spacing: Tokens.Space.sectionGap) {
            HStack(spacing: Tokens.Space.listItemHorizontal + 4) {
                ItemColorButton(model: model, detail: detail)
                VStack(alignment: .leading, spacing: 0) {
                    Text(detail.title.isEmpty ? "제목 없음" : detail.title)
                        .tokenFont(Tokens.Fonts.itemTitle)
                        .foregroundStyle(.token(Tokens.Colors.text))
                    if let website = detail.website {
                        Text(website)
                            .tokenFont(Tokens.Fonts.secondary)
                            .foregroundStyle(.token(Tokens.Colors.textSecondary))
                    }
                }
                .lineLimit(1)
            }
            ForEach(groups) { group in
                FieldGroup(group.title) {
                    ForEach(group.fields) { field in
                        DetailFieldRow(model: model, field: field, staticRendering: staticRendering)
                    }
                }
            }
            if !attachedFiles.isEmpty {
                FieldGroup("파일") {
                    ForEach(attachedFiles) { field in
                        FileFieldRow(model: model, field: field, staticRendering: staticRendering)
                    }
                }
            }
            if detail.type == "wifi" && detail.trashedMs == nil {
                WiFiPanel(model: model, staticRendering: staticRendering)
            }
            if !detail.tags.isEmpty {
                HStack(spacing: Tokens.Space.groupGap) {
                    ForEach(detail.tags, id: \.self) { Tag($0) }
                }
            }
        }
    }

    private var attachedFiles: [ItemDetail.Field] {
        detail.fields.filter { $0.file != nil }
    }

    private var groups: [DetailGroup] {
        let visible = detail.fields.filter { ($0.file == nil) && (!$0.text.isEmpty || $0.concealed) }
        var result: [DetailGroup] = []
        let loose = visible.filter { $0.section == nil }
        if !loose.isEmpty { result.append(DetailGroup(id: "", title: nil, fields: loose)) }
        for section in detail.sections {
            let fields = visible.filter { $0.section == section.id }
            if !fields.isEmpty { result.append(DetailGroup(id: section.id, title: section.label, fields: fields)) }
        }
        return result
    }
}

struct DetailGroup: Identifiable {
    let id: String
    let title: String?
    let fields: [ItemDetail.Field]
}

struct DetailFieldRow: View {
    let model: ItemsModel
    let field: ItemDetail.Field
    var staticRendering = false

    var body: some View {
        switch field.kind {
        case "totp":
            OneTimeCodeRow(model: model, label: field.label, staticRendering: staticRendering)
        case "recovery-codes":
            RecoveryCodesRow(model: model, field: field)
        case "passkey":
            FieldRow(field.label) {
                Text(field.text.isEmpty ? "패스키" : field.text)
            } actions: {
                Image(systemName: "person.badge.key.fill")
                    .foregroundStyle(.token(Tokens.Colors.accentIcon))
                    .frame(width: Tokens.Size.button, height: Tokens.Size.button)
                    .accessibilityHidden(true)
            }
        case "url":
            WebsiteRow(label: field.label, value: field.text) { model.copy(field) }
        default:
            if field.concealed {
                let shown = model.revealed[field.id]
                ConcealedFieldRow(label: field.label, value: shown, copy: { model.copy(field) }, toggle: { model.toggleReveal(field) })
            } else {
                CopyFieldRow(field.label, value: field.text) { model.copy(field) }
            }
        }
    }
}

struct OneTimeCodeRow: View {
    let model: ItemsModel
    let label: String
    let staticRendering: Bool

    var body: some View {
        if staticRendering {
            row(model.oneTimeCode())
        } else {
            TimelineView(.periodic(from: .now, by: 1)) { _ in
                row(model.oneTimeCode())
            }
        }
    }

    private func row(_ code: OneTimeCode?) -> some View {
        CopyingRow(label: label, copy: model.copyOneTimeCode) {
            Text(code.map { OneTimeCodeFormat.grouped($0.code) } ?? "")
                .tokenFont(Tokens.Fonts.number)
        } actions: {
            if let code {
                HStack(spacing: Tokens.Space.grid * 1.5) {
                    Text("\(Int(code.remainingSeconds))")
                        .tokenFont(Tokens.Fonts.secondary)
                        .monospacedDigit()
                        .foregroundStyle(.token(Tokens.Colors.textSecondary))
                    CountdownRing(remaining: code.remainingSeconds, period: code.period)
                }
                .padding(.trailing, Tokens.Space.grid)
            }
        }
    }
}

struct WebsiteRow: View {
    let label: String
    let value: String
    let copy: @MainActor () -> Void

    var body: some View {
        CopyingRow(label: label, copy: copy) {
            Text(host)
                .foregroundStyle(.token(Tokens.Colors.accentText))
        } actions: {
            if let url = URL(string: value), url.scheme != nil {
                Link(destination: url) {
                    Image(systemName: "globe")
                }
                .buttonStyle(.icon)
                .accessibilityLabel("열기")
            }
        }
    }

    private var host: String {
        URL(string: value)?.host() ?? value
    }
}

struct RecoveryCodesRow: View {
    let model: ItemsModel
    let field: ItemDetail.Field

    var body: some View {
        let open = model.revealed[field.id] != nil
        VStack(spacing: 0) {
            FieldRow(field.label) {
                Text(field.text)
                    .monospacedDigit()
            } actions: {
                Image(systemName: "chevron.right")
                    .rotationEffect(.degrees(open ? 90 : 0))
                    .foregroundStyle(.token(Tokens.Colors.textTertiary))
                    .frame(width: Tokens.Size.button, height: Tokens.Size.button)
                    .accessibilityHidden(true)
            }
            .contentShape(Rectangle())
            .onTapGesture { model.toggleReveal(field) }
            .accessibilityAddTraits(.isButton)
            .accessibilityLabel(open ? "복구 코드 접기" : "복구 코드 펼치기")
            if open {
                ForEach(Array(model.recoveryCodes(field).enumerated()), id: \.offset) { index, code in
                    Hairline()
                    CopyFieldRow("\(index + 1)", value: code.code) { model.copyRaw(code.code) }
                        .strikethrough(code.used)
                        .opacity(code.used ? 0.45 : 1)
                }
            }
        }
    }
}

// 누르면 복사하고 라벨 자리에 잠깐 복사됨을 보인다. 값이 숨김이 아니어도 미리 받지 않는 행이 쓴다.
struct CopyingRow<Value: View, Actions: View>: View {
    let label: String
    let copy: @MainActor () -> Void
    let value: Value
    let actions: Actions
    @State private var copied = false

    init(
        label: String,
        copy: @escaping @MainActor () -> Void,
        @ViewBuilder value: () -> Value,
        @ViewBuilder actions: () -> Actions
    ) {
        self.label = label
        self.copy = copy
        self.value = value()
        self.actions = actions()
    }

    var body: some View {
        FieldRow(copied ? "복사됨" : label, highlighted: copied) {
            value
        } actions: {
            actions
        }
        .contentShape(Rectangle())
        .onTapGesture(perform: perform)
        .accessibilityAddTraits(.isButton)
        .accessibilityAction(named: "복사", perform)
    }

    private func perform() {
        copy()
        copied = true
        Task { @MainActor in
            try? await Task.sleep(for: .seconds(1.2))
            copied = false
        }
    }
}

// 숨긴 값은 보기를 누를 때만 코어에서 꺼낸다. CopyFieldRow는 값을 미리 받아야 해서 따로 둔다.
struct ConcealedFieldRow: View {
    let label: String
    let value: String?
    let copy: @MainActor () -> Void
    let toggle: @MainActor () -> Void
    @State private var copied = false
    @State private var large = false

    var body: some View {
        FieldRow(copied ? "복사됨" : label, highlighted: copied) {
            Text(value ?? String(repeating: "•", count: 10))
        } actions: {
            if let value {
                Button {
                    large = true
                } label: {
                    Image(systemName: "textformat.size")
                }
                .buttonStyle(.icon)
                .accessibilityLabel("크게 보기")
                .popover(isPresented: $large) {
                    LargeType(value)
                        .padding(Tokens.Space.sectionGap)
                        .presentationCompactAdaptation(.sheet)
                }
            }
            Button(action: toggle) {
                Image(systemName: value == nil ? "eye" : "eye.slash")
            }
            .buttonStyle(.icon)
            .accessibilityLabel(value == nil ? "보기" : "가리기")
        }
        .contentShape(Rectangle())
        .onTapGesture(perform: perform)
        .accessibilityAddTraits(.isButton)
        .accessibilityAction(named: "복사", perform)
    }

    private func perform() {
        copy()
        copied = true
        Task { @MainActor in
            try? await Task.sleep(for: .seconds(1.2))
            copied = false
        }
    }
}
