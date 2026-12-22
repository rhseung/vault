import NetworkExtension
import SwiftUI
import VaultUI
import WatchLink

struct WatchHome: View {
    let link: WatchLinkModel

    private var payload: WatchPayload { link.payload }

    var body: some View {
        List {
            if !payload.approvals.isEmpty {
                Section("승인") {
                    ForEach(payload.approvals) { approval in
                        WatchApprovalRow(approval: approval, link: link)
                    }
                }
            }
            if !payload.codes.isEmpty {
                Section("인증 코드") {
                    TimelineView(.periodic(from: .now, by: 1)) { context in
                        ForEach(payload.codes) { code in
                            WatchCodeRow(code: code, now: context.date)
                        }
                    }
                }
            }
            if !payload.networks.isEmpty {
                Section("Wi-Fi") {
                    ForEach(payload.networks) { network in
                        WatchNetworkRow(network: network)
                    }
                }
            }
            if !payload.values.isEmpty {
                Section("즐겨찾기") {
                    ForEach(payload.values) { value in
                        NavigationLink {
                            WatchValueView(value: value)
                        } label: {
                            VStack(alignment: .leading) {
                                Text(value.title)
                                Text(value.label)
                                    .font(.footnote)
                                    .foregroundStyle(.secondary)
                            }
                        }
                    }
                }
            }
        }
        .overlay {
            if payload.isEmpty {
                ContentUnavailableView("즐겨찾기 없음", systemImage: "star")
            }
        }
        .navigationTitle("Vault")
    }
}

struct WatchCodeRow: View {
    let code: WatchCode
    let now: Date

    var body: some View {
        if let totp = Totp(uri: code.uri) {
            let remaining = totp.remaining(at: now)
            VStack(alignment: .leading, spacing: 2) {
                HStack {
                    Text(code.title)
                        .font(.footnote)
                        .foregroundStyle(.secondary)
                        .lineLimit(1)
                    Spacer(minLength: 0)
                    CountdownRing(remaining: Double(remaining), period: Double(totp.period), size: 14)
                }
                Text(OneTimeCodeFormat.grouped(totp.code(at: now)))
                    .font(.title3)
                    .monospacedDigit()
                    .contentTransition(.numericText())
            }
            .accessibilityElement(children: .combine)
        }
    }
}

struct WatchNetworkRow: View {
    let network: WatchNetwork
    @State private var joining = false
    @State private var failed = false

    var body: some View {
        Button {
            Task { await join() }
        } label: {
            HStack {
                VStack(alignment: .leading) {
                    Text(network.title)
                    if network.title != network.ssid {
                        Text(network.ssid)
                            .font(.footnote)
                            .foregroundStyle(.secondary)
                    }
                }
                Spacer(minLength: 0)
                if joining {
                    ProgressView()
                        .frame(width: 18)
                } else {
                    Image(systemName: failed ? "wifi.exclamationmark" : "wifi")
                        .foregroundStyle(failed ? .red : .secondary)
                        .accessibilityHidden(true)
                }
            }
        }
        .disabled(joining)
    }

    // 한 번만 연결한다. 이미 그 네트워크에 붙어 있으면 성공으로 본다.
    private func join() async {
        joining = true
        defer { joining = false }
        let configuration =
            network.password.isEmpty
            ? NEHotspotConfiguration(ssid: network.ssid)
            : NEHotspotConfiguration(ssid: network.ssid, passphrase: network.password, isWEP: network.security == "wep")
        configuration.joinOnce = true
        configuration.hidden = network.hidden
        do {
            try await NEHotspotConfigurationManager.shared.apply(configuration)
            failed = false
        } catch let error as NSError {
            let associated = NEHotspotConfigurationError.alreadyAssociated.rawValue
            failed = !(error.domain == NEHotspotConfigurationErrorDomain && error.code == associated)
        }
    }
}

struct WatchValueView: View {
    let value: WatchValue

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 6) {
                Text(value.label)
                    .font(.footnote)
                    .foregroundStyle(.secondary)
                Text(value.value)
                    .font(.title3)
                    .monospacedDigit()
            }
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        .navigationTitle(value.title)
    }
}

struct WatchApprovalRow: View {
    let approval: WatchApproval
    let link: WatchLinkModel
    @State private var unreachable = false

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            Text(approval.title)
            if let agent = approval.agent {
                Text(agent)
                    .font(.footnote)
                    .foregroundStyle(.secondary)
            }
            HStack {
                Button("거절") { unreachable = !link.answer(approval.id, approve: false) }
                    .tint(.red)
                Button("허용") { unreachable = !link.answer(approval.id, approve: true) }
            }
            .buttonStyle(.bordered)
            if unreachable {
                Text("iPhone에 닿지 않아요")
                    .font(.footnote)
                    .foregroundStyle(.red)
            }
        }
    }
}
