#if os(macOS)
import SwiftUI
import VaultKit
import VaultUI

struct SavedWiFi: Identifiable, Hashable {
    let ssid: String
    let security: String

    var id: String { ssid }
}

// macOS는 시스템 키체인의 Wi-Fi 비밀번호를 SSID마다 관리자 암호로 묻는다. 그래서 고른 것만 읽는다.
struct MacWiFiImport: View {
    let model: ItemsModel
    let done: () -> Void
    @State private var saved: [SavedWiFi]
    @State private var picked: Set<String>
    @State private var problem: String?
    @State private var working = false
    private let preset: Bool

    init(model: ItemsModel, initial: [SavedWiFi]? = nil, initialPicks: Set<String> = [], done: @escaping () -> Void) {
        self.model = model
        self.done = done
        _saved = State(initialValue: initial ?? [])
        _picked = State(initialValue: initialPicks)
        preset = initial != nil
    }

    var body: some View {
        VStack(alignment: .leading, spacing: Tokens.Space.sectionGap) {
            Text("Mac에 저장된 Wi-Fi")
                .tokenFont(Tokens.Fonts.title)
                .foregroundStyle(.token(Tokens.Colors.text))
            if saved.count > 1 {
                FieldGroup {
                    Toggle(sources: saved.map { binding($0.ssid) }, isOn: \.self) {
                        FieldRow("모두 선택") {
                            Text("\(picked.count) / \(saved.count)")
                                .monospacedDigit()
                        } actions: {
                            EmptyView()
                        }
                    }
                    .toggleStyle(.vaultCheckbox)
                }
            }
            // ImageRenderer는 ScrollView 안을 그리지 않으므로 미리 받은 목록(스냅숏)은 그대로 놓는다.
            if preset {
                networks
                Spacer(minLength: 0)
            } else {
                ScrollView { networks }
            }
            HStack(spacing: Tokens.Space.grid * 2) {
                if let problem {
                    Text(problem)
                        .tokenFont(Tokens.Fonts.secondary)
                        .foregroundStyle(.token(Tokens.Colors.warning))
                }
                Spacer()
                Button("취소", action: done)
                    .buttonStyle(.capsule())
                    .keyboardShortcut(.cancelAction)
                Button("가져오기") { run() }
                    .buttonStyle(.capsule(.primary))
                    .keyboardShortcut(.defaultAction)
                    .disabled(picked.isEmpty || working)
            }
        }
        .padding(Tokens.Space.sectionGap)
        .frame(width: 440, height: 480)
        .background(.token(Tokens.Colors.background))
        .task {
            if !preset { load() }
        }
    }

    private var networks: some View {
        FieldGroup {
            ForEach(saved) { network in
                Toggle(isOn: binding(network.ssid)) {
                    FieldRow(network.ssid) {
                        Text(Self.securityTitle(network.security))
                    } actions: {
                        EmptyView()
                    }
                }
                .toggleStyle(.vaultCheckbox)
            }
        }
    }

    private func binding(_ ssid: String) -> Binding<Bool> {
        Binding(
            get: { picked.contains(ssid) },
            set: { on in
                if on { picked.insert(ssid) } else { picked.remove(ssid) }
            }
        )
    }

    private func load() {
        do {
            saved = try WiFi.savedSSIDs()
                .map { SavedWiFi(ssid: $0.ssid, security: $0.security) }
                .sorted { $0.ssid.localizedStandardCompare($1.ssid) == .orderedAscending }
        } catch {
            problem = "Wi-Fi 목록을 읽지 못함"
        }
    }

    private func run() {
        working = true
        defer { working = false }
        var networks: [WiFiNetwork] = []
        var skipped = 0
        for network in saved where picked.contains(network.ssid) {
            if let found = try? WiFi.keychainNetwork(ssid: network.ssid, security: network.security) {
                networks.append(found)
            } else {
                skipped += 1
            }
        }
        guard !networks.isEmpty else {
            problem = "비밀번호를 하나도 읽지 못함"
            return
        }
        do {
            _ = try model.importWiFi(networks)
            if skipped == 0 {
                done()
            } else {
                problem = "\(skipped)개는 비밀번호를 읽지 못함"
                picked.removeAll()
            }
        } catch {
            problem = "가져오지 못함"
        }
    }

    static func securityTitle(_ security: String) -> String {
        switch security {
        case "none": "열림"
        case "wep": "WEP"
        case "wpa": "WPA"
        case "wpa3": "WPA3"
        default: "WPA2"
        }
    }
}
#endif
