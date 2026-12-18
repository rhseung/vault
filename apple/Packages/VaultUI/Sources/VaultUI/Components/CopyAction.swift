import SwiftUI

public enum CopyTarget: Hashable, Sendable {
    case selection
    case username
    case oneTimeCode
}

// 포커스된 필드 행이나 선택된 아이템이 내놓는 복사 동작.
// 앱 메뉴의 ⌘C, ⌘⇧C, ⌘⌥C가 이것을 부른다.
public struct CopyAction {
    public let targets: Set<CopyTarget>
    private let action: @MainActor (CopyTarget) -> Void

    public init(targets: Set<CopyTarget> = [.selection], perform action: @escaping @MainActor (CopyTarget) -> Void) {
        self.targets = targets
        self.action = action
    }

    @MainActor
    public func perform(_ target: CopyTarget) {
        guard targets.contains(target) else { return }
        action(target)
    }
}

extension FocusedValues {
    @Entry public var vaultCopy: CopyAction?
}
