import SwiftUI
import VaultKit
import VaultUI

struct PasswordGeneratorOptions: Equatable {
    enum Style: String, CaseIterable, Identifiable {
        case strong, alphanumeric, words

        var id: String { rawValue }

        var title: String {
            switch self {
            case .strong: "강력"
            case .alphanumeric: "영문과 숫자"
            case .words: "단어"
            }
        }
    }

    var style = Style.strong
    var length = 20.0

    // 길이와 문자 종류는 passwordrules 문법으로 넘겨 가입 폼과 같은 생성기를 쓴다.
    var rules: String? {
        let length = Int(length)
        switch style {
        case .strong:
            return "minlength: \(length); maxlength: \(length); required: lower; required: upper; required: digit; required: special;"
        case .alphanumeric:
            return "minlength: \(length); maxlength: \(length); required: lower; required: upper; required: digit;"
        case .words:
            return nil
        }
    }

    func generate() -> String? {
        let made = try? PasswordSuggestions.make(host: nil, rules: rules, confirmRules: nil, quirks: nil)
        let wanted: SuggestedPassword.Kind = style == .words ? .passphrase : .strong
        return made?.first { $0.kind == wanted }?.value
    }
}

struct PasswordGeneratorPanel: View {
    let use: (String) -> Void
    @State private var options = PasswordGeneratorOptions()
    @State private var value: String

    init(initial: String? = nil, use: @escaping (String) -> Void) {
        self.use = use
        _value = State(initialValue: initial ?? PasswordGeneratorOptions().generate() ?? "")
    }

    var body: some View {
        VStack(alignment: .leading, spacing: Tokens.Space.grid * 3) {
            Text(value)
                .tokenFont(Tokens.Fonts.bodyStrong)
                .monospacedDigit()
                .textSelection(.enabled)
                .lineLimit(2)
                .frame(maxWidth: .infinity, minHeight: 40, alignment: .leading)
            HStack(spacing: Tokens.Space.grid) {
                ForEach(PasswordGeneratorOptions.Style.allCases) { style in
                    Button(style.title) { options.style = style }
                        .buttonStyle(.capsule(options.style == style ? .plain : .secondary))
                }
            }
            if options.style != .words {
                HStack(spacing: Tokens.Space.grid * 2) {
                    Slider(value: $options.length, in: 8...64, step: 1)
                    Text("\(Int(options.length))자")
                        .monospacedDigit()
                        .frame(width: 36, alignment: .trailing)
                }
            }
            HStack(spacing: Tokens.Space.grid * 2) {
                Button("다시 만들기", action: regenerate)
                    .buttonStyle(.capsule())
                Spacer()
                Button("넣기") { use(value) }
                    .buttonStyle(.capsule(.primary))
                    .disabled(value.isEmpty)
            }
        }
        .padding(Tokens.Space.grid * 3)
        .frame(width: 320)
        .onChange(of: options) { regenerate() }
    }

    private func regenerate() {
        value = options.generate() ?? ""
    }
}

struct GeneratePasswordButton: View {
    @Binding var value: String
    @State private var open = false

    var body: some View {
        Button {
            open = true
        } label: {
            Image(systemName: "wand.and.stars")
                .accessibilityLabel("비밀번호 만들기")
        }
        .buttonStyle(.icon)
        .popover(isPresented: $open, arrowEdge: .bottom) {
            PasswordGeneratorPanel { made in
                value = made
                open = false
            }
        }
    }
}
