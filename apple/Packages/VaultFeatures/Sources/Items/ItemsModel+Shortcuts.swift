import Foundation
import VaultKit

public enum ShortcutField: String, CaseIterable, Sendable {
    case password, username, code
}

extension ItemsModel {
    // 단축어 "Vault에서 OO 복사". 제목이 같은 항목을 먼저, 없으면 제목에 들어 있는 항목을 쓴다. 복사한 항목 제목을 돌려준다.
    public func copyForShortcut(_ name: String, field: ShortcutField) -> String? {
        let wanted = name.trimmingCharacters(in: .whitespaces)
        guard !wanted.isEmpty else { return nil }
        let candidates = summaries.values.sorted { $0.title.localizedStandardCompare($1.title) == .orderedAscending }
        guard
            let item = candidates.first(where: { $0.title.caseInsensitiveCompare(wanted) == .orderedSame })
                ?? candidates.first(where: { $0.title.localizedCaseInsensitiveContains(wanted) })
        else { return nil }
        switch field {
        case .code:
            guard let code = oneTimeCode(for: item.id) else { return nil }
            copier(code.code, true)
        case .password, .username:
            guard let value = revealField(field.rawValue, of: item.id), !value.isEmpty else { return nil }
            copier(value, field == .password)
        }
        return item.title
    }

    // 위젯에 보일 즐겨찾기 2FA. 설정에서 켠 경우에만 앱이 이 목록을 기기 키체인에 둔다.
    public func favoriteCodes() -> [WidgetCode] {
        twoFactorItems.filter(\.favorite).compactMap { item in
            revealField("otp", of: item.id).map { WidgetCode(id: item.id, title: item.title, uri: $0) }
        }
    }

    // "볼 때 다시 확인" 칸은 approved 없이는 nil이 된다.
    func revealField(_ field: String, of id: String, approved: Bool = false) -> String? {
        let result = try? engine.run("item.reveal", input: FieldInput(id: id, field: field), approved: approved)
        return result.flatMap { try? decoder.decode(FieldValues.self, from: $0.output).values[field] }
    }
}

private struct FieldInput: Encodable {
    let id: String
    let field: String
}

private struct FieldValues: Decodable {
    let values: [String: String]
}
