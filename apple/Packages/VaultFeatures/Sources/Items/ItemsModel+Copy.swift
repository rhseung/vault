import VaultUI

// 목록에서 항목을 고른 채로 ⌘C는 비밀번호, ⇧⌘C는 아이디, ⌥⌘C는 일회용 코드를 복사한다.
extension ItemsModel {
    var selectionCopy: CopyAction? {
        guard let detail, detail.trashedMs == nil else { return nil }
        var targets: Set<CopyTarget> = []
        if detail.fields.contains(where: { $0.id == "password" }) { targets.insert(.selection) }
        if detail.fields.contains(where: { $0.id == "username" }) { targets.insert(.username) }
        if detail.fields.contains(where: { $0.kind == "totp" }) { targets.insert(.oneTimeCode) }
        guard !targets.isEmpty else { return nil }
        return CopyAction(targets: targets) { [weak self] target in self?.copySelection(target) }
    }

    func copySelection(_ target: CopyTarget) {
        switch target {
        case .selection: copyField("password")
        case .username: copyField("username")
        case .oneTimeCode: copyOneTimeCode()
        }
    }

    private func copyField(_ id: String) {
        if let field = detail?.fields.first(where: { $0.id == id }) { copy(field) }
    }
}
