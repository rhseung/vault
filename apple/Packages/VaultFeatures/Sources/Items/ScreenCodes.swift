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
    // QR은 찾았고 화면 글자(사이트 주소, 복구 코드)는 아직 읽는 중이다.
    var isReadingText = false
    // 저장한 뒤에야 읽힌 복구 코드. 묻지 않고 넣지 않는다.
    var offersRecoveryCodes = false
    private var pickedTarget = false
    private var savedItem: (id: String, uri: String)?
    private var currentScan = 0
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
        currentScan += 1
        let scan = currentScan
        reset()
        do {
            let shots = try await ScreenScanner.capture()
            var findings = try await Task.detached { try ScreenScanner.readCodes(shots) }.value
            guard scan == currentScan else { return }
            load(findings, isReadingText: true)
            findings.merge(try await Task.detached { try ScreenScanner.readText(shots) }.value)
            guard scan == currentScan else { return }
            load(findings)
        } catch {
            guard scan == currentScan else { return }
            isReadingText = false
            if phase == .scanning {
                phase = CGPreflightScreenCaptureAccess() ? .empty : .denied
            }
        }
    }

    private func reset() {
        phase = .scanning
        codes = []
        chosen = nil
        target = nil
        recoveryCodes = []
        website = nil
        isReadingText = false
        offersRecoveryCodes = false
        pickedTarget = false
        savedItem = nil
    }

    func load(_ findings: ScreenFindings, isReadingText: Bool = false) {
        self.isReadingText = isReadingText
        website = findings.website
        recoveryCodes = findings.recoveryCodes
        keepsRecoveryCodes = findings.recoveryCodesTitled
        if let savedItem {
            if let website { items.addWebsite(website, uri: savedItem.uri, to: savedItem.id) }
            offersRecoveryCodes = !recoveryCodes.isEmpty
            return
        }
        // 설정 키는 QR과 같은 값을 글자로 적은 것이라 QR이 있으면 보지 않는다.
        let links =
            findings.otpLinks.isEmpty
            ? findings.setupKeys.compactMap { try? TwoFactor.link(forSetupKey: $0, issuer: nil, account: nil) }
            : findings.otpLinks
        codes = links.compactMap { items.matchCode($0, website: findings.website) }
        guard let first = codes.first else {
            if !isReadingText { phase = .empty }
            return
        }
        if let chosenCode {
            if !pickedTarget { choose(chosenCode.id) }
        } else {
            choose(first.id)
        }
        if phase == .scanning { phase = .choosing }
    }

    // 이미 2단계 인증이 있는 로그인은 덮어쓰지 않도록 맨 앞 후보에서 뺀다.
    func choose(_ id: String) {
        chosen = id
        pickedTarget = false
        target = fixedItem ?? codes.first { $0.id == id }?.candidates.first { !$0.hasOtp }?.id
    }

    func pick(_ target: String?) {
        self.target = target
        pickedTarget = true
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
        guard let saved else {
            phase = .failed
            return
        }
        savedItem = (saved, code.uri)
        phase = .saved(items.summaries[saved]?.title ?? "")
    }

    func addRecoveryCodes() {
        guard let savedItem, items.addRecoveryCodes(recoveryCodes, to: savedItem.id) else { return }
        offersRecoveryCodes = false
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
    // 패널은 잠겨도 남아 있다. 공유 금고 엔진은 잠겨도 상태를 들고 있어서 저장 전에 직접 확인한다.
    func attachCode(uri: String, to id: String?, title: String?, website: String?, recoveryCodes: [String]) -> String? {
        guard engine.isUnlocked else { return nil }
        var saved: String?
        perform {
            let result = try engine.run("item.otp-set", input: AttachInput(id: id, uri: uri, title: title, website: website))
            record(result.effects)
            let output = try decoder.decode(AttachOutput.self, from: result.output)
            if !recoveryCodes.isEmpty {
                try appendRecoveryCodes(recoveryCodes, to: output.id)
            }
            copyOneTimeCode(for: output.id)
            saved = output.id
        }
        if let saved { selection = saved }
        return saved
    }

    // 같은 코드를 다시 넣는 요청이라 비어 있던 웹사이트만 채워진다.
    // 저장한 뒤 뒤에서 하는 일이라 그사이 잠겼거나 지워졌으면 오류를 띄우지 않고 그만둔다.
    func addWebsite(_ website: String, uri: String, to id: String) {
        let input = AttachInput(id: id, uri: uri, title: nil, website: website)
        guard engine.isUnlocked, let result = try? engine.run("item.otp-set", input: input), !result.effects.isEmpty else { return }
        record(result.effects)
        reload()
    }

    func addRecoveryCodes(_ codes: [String], to id: String) -> Bool {
        guard engine.isUnlocked else { return false }
        var added = false
        perform {
            try appendRecoveryCodes(codes, to: id)
            added = true
        }
        return added
    }

    private func appendRecoveryCodes(_ codes: [String], to id: String) throws {
        let input = RecoveryInput(id: id, text: codes.joined(separator: "\n"), append: true)
        record(try engine.run("item.recovery-codes-set", input: input).effects)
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
