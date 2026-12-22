#if os(macOS)
import AppKit
import Foundation
import Observation
import VaultKit
import VaultUI

struct ScreenCode: Identifiable, Equatable {
    struct Candidate: Decodable, Equatable, Identifiable {
        let id: String
        let title: String
        let username: String
        let hasOtp: Bool
    }

    let uri: String
    let issuer: String?
    let account: String?
    let candidates: [Candidate]

    var id: String { uri }
    var title: String { issuer ?? account ?? "설정 키" }
}

@MainActor
@Observable
final class ScreenCodeModel {
    enum Phase: Equatable {
        case scanning, denied, empty, choosing, failed
        case saved(String)
    }

    var phase = Phase.scanning
    var codes: [ScreenCode] = []
    var chosen: String?
    var target: String?
    var recoveryCodes: [String] = []
    var keepsRecoveryCodes = true
    var website: String?
    let items: ItemsModel
    let fixedItem: String?
    var close: @MainActor () -> Void = {}

    init(items: ItemsModel, fixedItem: String? = nil) {
        self.items = items
        self.fixedItem = fixedItem
    }

    var chosenCode: ScreenCode? { codes.first { $0.id == chosen } }

    var targetTitle: String {
        guard let target else { return "새 로그인" }
        return chosenCode?.candidates.first { $0.id == target }?.title ?? items.summaries[target]?.title ?? "새 로그인"
    }

    func scan() async {
        phase = .scanning
        do {
            load(try await ScreenScanner.scan())
        } catch {
            phase = CGPreflightScreenCaptureAccess() ? .empty : .denied
        }
    }

    func load(_ findings: ScreenFindings) {
        website = findings.website
        let keys = findings.setupKeys.compactMap { try? TwoFactor.link(forSetupKey: $0, issuer: nil, account: nil) }
        codes = (findings.otpLinks + keys).compactMap { items.matchCode($0, website: findings.website) }
        recoveryCodes = findings.recoveryCodes
        guard let first = codes.first else {
            phase = .empty
            return
        }
        choose(first.id)
        phase = .choosing
    }

    // 이미 2단계 인증이 있는 로그인은 덮어쓰지 않도록 맨 앞 후보에서 뺀다.
    func choose(_ id: String) {
        chosen = id
        target = fixedItem ?? codes.first { $0.id == id }?.candidates.first { !$0.hasOtp }?.id
    }

    func save() {
        guard let code = chosenCode else { return }
        let saved = items.attachCode(
            uri: code.uri,
            to: target,
            title: code.issuer ?? website,
            website: website,
            recoveryCodes: keepsRecoveryCodes ? recoveryCodes : []
        )
        phase = saved.map { .saved($0) } ?? .failed
    }

    func openSettings() {
        guard let url = URL(string: "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture") else { return }
        NSWorkspace.shared.open(url)
    }
}

extension ItemsModel {
    // 화면에 떠 있는 2FA QR을 찾아 로그인에 붙인다. 창과 상관없는 떠 있는 패널로 띄운다.
    public func findCodesOnScreen(for item: String? = nil) {
        let model = ScreenCodeModel(items: self, fixedItem: item)
        model.close = { PanelStack.shared.dismiss(id: ScreenCodePanel.panelID) }
        PanelStack.shared.present(id: ScreenCodePanel.panelID) { ScreenCodePanel(model: model) }
        Task { await model.scan() }
    }

    func matchCode(_ uri: String, website: String?) -> ScreenCode? {
        guard
            let result = try? engine.run("item.otp-match", input: MatchInput(uri: uri, website: website)),
            let output = try? decoder.decode(MatchOutput.self, from: result.output)
        else { return nil }
        return ScreenCode(uri: uri, issuer: output.issuer, account: output.account, candidates: output.candidates)
    }

    // 붙인 뒤 지금 코드를 숨김 표시로 복사해 사이트의 확인 칸에 바로 붙여 넣게 한다.
    func attachCode(uri: String, to id: String?, title: String?, website: String?, recoveryCodes: [String]) -> String? {
        var saved: String?
        perform {
            let result = try engine.run("item.otp-set", input: AttachInput(id: id, uri: uri, title: title, website: website))
            record(result.effects)
            let output = try decoder.decode(AttachOutput.self, from: result.output)
            if !recoveryCodes.isEmpty {
                let text = recoveryCodes.joined(separator: "\n")
                record(try engine.run("item.recovery-codes-set", input: RecoveryInput(id: output.id, text: text, append: true)).effects)
            }
            copyOneTimeCode(for: output.id)
            saved = output.id
        }
        guard let saved else { return nil }
        selection = saved
        return summaries[saved]?.title ?? ""
    }
}

private struct MatchInput: Encodable {
    let uri: String
    let website: String?
}

private struct MatchOutput: Decodable {
    let issuer: String?
    let account: String?
    let candidates: [ScreenCode.Candidate]
}

private struct AttachInput: Encodable {
    let id: String?
    let uri: String
    let title: String?
    let website: String?
}

private struct AttachOutput: Decodable {
    let id: String
}

private struct RecoveryInput: Encodable {
    let id: String
    let text: String
    let append: Bool
}
#endif
