import Foundation

extension ItemsModel {
    // 코드 탭과 목록 오른쪽 코드는 고른 항목과 상관없이 항목마다 받는다.
    func oneTimeCode(for id: String, approved: Bool = false) -> OneTimeCode? {
        try? decoder.decode(OneTimeCode.self, from: engine.run("item.otp-code", input: CodeInput(id: id), approved: approved).output)
    }

    func copyOneTimeCode(for id: String) {
        if let code = oneTimeCode(for: id) { copier(code.code, true) }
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
