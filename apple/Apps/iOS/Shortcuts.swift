import AppIntents
import Items
import VaultKit

enum CopyField: String, AppEnum {
    case password, username, code

    static let typeDisplayRepresentation: TypeDisplayRepresentation = "칸"
    static let caseDisplayRepresentations: [CopyField: DisplayRepresentation] = [
        .password: "비밀번호",
        .username: "아이디",
        .code: "인증 코드",
    ]

    var field: ShortcutField {
        switch self {
        case .password: .password
        case .username: .username
        case .code: .code
        }
    }
}

// "Vault에서 OO 복사". 값을 꺼내려면 금고를 열어야 해서 앱을 앞으로 띄우고 Face ID를 거친다.
struct CopyFromVault: AppIntent {
    static let title: LocalizedStringResource = "Vault에서 복사"
    static let openAppWhenRun = true

    @Parameter(title: "항목")
    var item: String

    @Parameter(title: "칸", default: .password)
    var field: CopyField

    static var parameterSummary: some ParameterSummary {
        Summary("Vault에서 \(\.$item)의 \(\.$field) 복사")
    }

    @MainActor
    func perform() async throws -> some IntentResult & ProvidesDialog {
        guard let copied = await ShortcutInbox.shared.copy(item, field: field.field) else {
            return .result(dialog: "\(item) 없음")
        }
        return .result(dialog: "\(copied) 복사됨")
    }
}

struct VaultShortcuts: AppShortcutsProvider {
    static var appShortcuts: [AppShortcut] {
        AppShortcut(
            intent: CopyFromVault(),
            phrases: ["\(.applicationName)에서 복사"],
            shortTitle: "복사",
            systemImageName: "doc.on.doc"
        )
    }
}

@MainActor
final class ShortcutInbox {
    static let shared = ShortcutInbox()
    weak var services: PhoneServices?

    // 앱이 막 떠서 잠겨 있으면 PhoneRoot가 Face ID를 띄운다. 30초 안에 열리지 않으면 그만둔다.
    func copy(_ name: String, field: ShortcutField) async -> String? {
        guard let services else { return nil }
        for _ in 0..<60 where services.session.lock.isLocked {
            try? await Task.sleep(for: .milliseconds(500))
        }
        guard !services.session.lock.isLocked else { return nil }
        services.model.reload()
        return await services.model.copyForShortcut(name, field: field)
    }
}
