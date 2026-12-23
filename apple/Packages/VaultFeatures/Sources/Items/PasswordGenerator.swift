import SwiftUI
import VaultKit
import VaultUI

struct PasswordGeneratorOptions: Equatable, Codable {
    enum Style: String, CaseIterable, Identifiable, Codable {
        case random, words, pin

        var id: String { rawValue }

        var title: String {
            switch self {
            case .random: "무작위"
            case .words: "단어"
            case .pin: "PIN"
            }
        }

        var range: ClosedRange<Double> {
            switch self {
            case .random: 8...64
            case .words: 3...10
            case .pin: 4...12
            }
        }
    }

    static let storageKey = "passwordGenerator"

    var style = Style.random
    var length = 20.0
    var words = 4.0
    var pinLength = 6.0
    var digits = true
    var symbols = true
    var avoidAmbiguous = false

    static func stored(_ defaults: UserDefaults = .standard) -> Self {
        defaults.data(forKey: storageKey).flatMap { try? JSONDecoder().decode(Self.self, from: $0) } ?? Self()
    }

    func store(_ defaults: UserDefaults = .standard) {
        defaults.set(try? JSONEncoder().encode(self), forKey: Self.storageKey)
    }

    var count: Double {
        get {
            switch style {
            case .random: length
            case .words: words
            case .pin: pinLength
            }
        }
        set {
            switch style {
            case .random: length = newValue
            case .words: words = newValue
            case .pin: pinLength = newValue
            }
        }
    }

    var unit: String {
        switch style {
        case .random: "\(Int(length))자"
        case .words: "\(Int(words))단어"
        case .pin: "\(Int(pinLength))자리"
        }
    }

    var passwordStyle: PasswordStyle {
        switch style {
        case .random: .random(length: Int(length), digits: digits, symbols: symbols, avoidAmbiguous: avoidAmbiguous)
        case .words: .words(Int(words))
        case .pin: .pin(Int(pinLength))
        }
    }

    func generate() -> String? {
        try? PasswordSuggestions.generate(passwordStyle)
    }
}

// 만든 값은 메모리에만 두고 잠글 때 지운다.
@MainActor
enum GeneratedHistory {
    static let limit = 10
    private(set) static var values: [String] = []

    static func add(_ value: String) {
        guard !value.isEmpty else { return }
        values.removeAll { $0 == value }
        values.insert(value, at: 0)
        values = Array(values.prefix(limit))
    }

    static func clear() {
        values = []
    }
}

struct PasswordGeneratorPanel: View {
    let use: (String) -> Void
    @State private var options: PasswordGeneratorOptions
    @State private var value: String

    init(initial: String? = nil, use: @escaping (String) -> Void) {
        self.use = use
        let options = PasswordGeneratorOptions.stored()
        _options = State(initialValue: options)
        _value = State(initialValue: initial ?? options.generate() ?? "")
    }

    var body: some View {
        VStack(alignment: .leading, spacing: Tokens.Space.grid * 3) {
            Text(value)
                .tokenFont(Tokens.Fonts.bodyStrong)
                .monospacedDigit()
                .textSelection(.enabled)
                .lineLimit(3)
                .frame(maxWidth: .infinity, minHeight: 40, alignment: .leading)
            HStack(spacing: Tokens.Space.grid) {
                ForEach(PasswordGeneratorOptions.Style.allCases) { style in
                    Button(style.title) { options.style = style }
                        .buttonStyle(.capsule(options.style == style ? .plain : .secondary))
                }
            }
            HStack(spacing: Tokens.Space.grid * 2) {
                Slider(value: $options.count, in: options.style.range, step: 1)
                Text(options.unit)
                    .monospacedDigit()
                    .frame(width: 48, alignment: .trailing)
            }
            if options.style == .random {
                VStack(alignment: .leading, spacing: Tokens.Space.grid * 2) {
                    Toggle("숫자", isOn: $options.digits)
                    Toggle("기호", isOn: $options.symbols)
                    Toggle("헷갈리는 문자 빼기", isOn: $options.avoidAmbiguous)
                }
                .toggleStyle(.vaultCheckbox)
            }
            HStack(spacing: Tokens.Space.grid * 2) {
                Button("다시 만들기", action: regenerate)
                    .buttonStyle(.capsule())
                historyMenu
                Spacer()
                Button("넣기") {
                    GeneratedHistory.add(value)
                    use(value)
                }
                .buttonStyle(.capsule(.primary))
                .disabled(value.isEmpty)
            }
        }
        .padding(Tokens.Space.grid * 3)
        .frame(width: 320)
        .onChange(of: options) {
            options.store()
            regenerate()
        }
    }

    @ViewBuilder private var historyMenu: some View {
        if !GeneratedHistory.values.isEmpty {
            Menu {
                ForEach(GeneratedHistory.values, id: \.self) { old in
                    Button(old) { value = old }
                }
            } label: {
                Image(systemName: "clock.arrow.circlepath")
                    .accessibilityLabel("최근 만든 비밀번호")
            }
            .menuStyle(.button)
            .buttonStyle(.icon)
            .fixedSize()
        }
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
            .onGlass()
        }
    }
}
