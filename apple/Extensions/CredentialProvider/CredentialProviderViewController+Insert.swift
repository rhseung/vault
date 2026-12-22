#if os(iOS)
import AuthenticationServices
import TextInsert
import VaultKit

// 키보드의 "자동완성 > 암호/텍스트"로 신분증 번호, 계좌, 토큰 같은 값을 글자로 넣는다.
// 가입 폼의 비밀번호 만들기와 저장도 여기서 받는다(iOS 26.2).
extension CredentialProviderViewController {
    override func prepareInterfaceForUserChoosingTextToInsert() {
        showUnlock { [weak self] in
            guard let self else { return }
            let items = (try? self.textItems()) ?? []
            self.host(
                TextPickerView(
                    items: items,
                    pick: { [weak self] item, field in self?.insert(item: item, field: field) },
                    cancel: { [weak self] in self?.cancel(.userCanceled) }
                )
            )
        }
    }

    private func textItems() throws -> [InsertItem] {
        let output = try open().run("autofill.provider-texts", input: EmptyInput()).output
        return try decoder.decode(TextItems.self, from: output).items
    }

    private func insert(item: String, field: String) {
        do {
            let output = try open().run("autofill.provider-text", input: TextRequest(item: item, field: field)).output
            let text = try decoder.decode(TextOutput.self, from: output).text
            extensionContext.completeRequest(withTextToInsert: text, completionHandler: nil)
        } catch {
            cancel(.failed)
        }
    }

    @available(iOS 26.2, *)
    override func performWithoutUserInteraction(generatePasswordsRequest: ASGeneratePasswordsRequest) {
        generate(generatePasswordsRequest)
    }

    @available(iOS 26.2, *)
    override func prepareInterface(for generatePasswordsRequest: ASGeneratePasswordsRequest) {
        generate(generatePasswordsRequest)
    }

    @available(iOS 26.2, *)
    private func generate(_ request: ASGeneratePasswordsRequest) {
        let service = request.serviceIdentifier
        let suggestions = try? PasswordSuggestions.make(
            host: service.type == .URL ? URL(string: service.identifier)?.host() : service.identifier,
            rules: request.passwordFieldPasswordRules,
            confirmRules: request.confirmPasswordFieldPasswordRules,
            quirks: request.passwordRulesFromQuirks
        )
        guard let suggestions, !suggestions.isEmpty else {
            cancel(.failed)
            return
        }
        let results = suggestions.map { suggestion in
            let kind: ASGeneratedPassword.Kind =
                switch suggestion.kind {
                case .strong: .strong
                case .alphanumeric: .alphanumeric
                case .passphrase: .passphrase
                }
            return ASGeneratedPassword(kind: kind, value: suggestion.value)
        }
        extensionContext.completeGeneratePasswordRequest(results: results, completionHandler: nil)
    }

    // 잠겨 있으면 Face ID 화면이 필요하므로 화면이 있는 쪽으로 넘긴다.
    @available(iOS 26.2, *)
    override func performWithoutUserInteractionIfPossible(savePasswordRequest: ASSavePasswordRequest) {
        guard vaultIsOpen else {
            cancel(.userInteractionRequired)
            return
        }
        save(savePasswordRequest)
    }

    @available(iOS 26.2, *)
    override func prepareInterface(for savePasswordRequest: ASSavePasswordRequest) {
        showUnlock { [weak self] in self?.save(savePasswordRequest) }
    }

    @available(iOS 26.2, *)
    private func save(_ request: ASSavePasswordRequest) {
        let service = request.serviceIdentifier
        let url = service.type == .URL ? service.identifier : "https://\(service.identifier)"
        let input = SaveLogin(url: url, username: request.credential.user, password: request.credential.password, title: request.title)
        do {
            let vault = try open()
            _ = try vault.run("autofill.save-login", input: input)
            extensionContext.completeSavePasswordRequest(completionHandler: nil)
            Task { await CredentialIdentities.refresh(from: vault.engine) }
        } catch {
            cancel(.failed)
        }
    }
}

private struct EmptyInput: Encodable {}

private struct TextItems: Decodable {
    let items: [InsertItem]
}

private struct TextRequest: Encodable {
    let item: String
    let field: String
}

private struct TextOutput: Decodable {
    let text: String
}

private struct SaveLogin: Encodable {
    let url: String
    let username: String
    let password: String
    let title: String?
}
#endif
