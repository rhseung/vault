import Foundation

extension ItemsModel {
    // 코드 탭과 목록 오른쪽 코드는 고른 항목과 상관없이 항목마다 받는다.
    func oneTimeCode(for id: String, approved: Bool = false) -> OneTimeCode? {
        try? decoder.decode(OneTimeCode.self, from: engine.run("item.otp-code", input: CodeInput(id: id), approved: approved).output)
    }

    func copyOneTimeCode(for id: String) {
        guard needsReauth("otp", of: id) else {
            if let code = oneTimeCode(for: id) { copier(code.code, true) }
            return
        }
        Task { @MainActor [weak self] in
            guard let self, await confirm("일회용 코드 복사"), let code = oneTimeCode(for: id, approved: true) else { return }
            copier(code.code, true)
        }
    }

    var twoFactorItems: [ItemSummary] {
        summaries.values.filter(\.twoFactor).sorted { $0.title.localizedStandardCompare($1.title) == .orderedAscending }
    }

    var favoriteItems: [ItemSummary] {
        items.filter(\.favorite)
    }
}

private struct CodeInput: Encodable {
    let id: String
}
