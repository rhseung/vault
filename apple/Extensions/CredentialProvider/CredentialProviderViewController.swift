import AuthenticationServices
import SwiftUI
import VaultKit
import VaultUI

// 시스템 자동완성 요청을 받는다. 금고는 App Group의 마지막 사본을 이 기기 사본으로 열어 읽고,
// 바뀐 것(패스키 등록, 서명 카운터)은 대기열에 넣어 본 앱이 CloudKit에 보낸다.
final class CredentialProviderViewController: ASCredentialProviderViewController {
    private lazy var vault: SharedVault? = try? SharedVault(appGroup: ProviderAppGroup.identifier)
    private let decoder: JSONDecoder = {
        let decoder = JSONDecoder()
        decoder.keyDecodingStrategy = .convertFromSnakeCase
        return decoder
    }()

    // MARK: 목록에서 고르기

    override func prepareCredentialList(
        for serviceIdentifiers: [ASCredentialServiceIdentifier],
        requestParameters: ASPasskeyCredentialRequestParameters
    ) {
        show { [weak self] in
            guard let self, let identities = try self.identities() else { return [] }
            let services = serviceIdentifiers.map(\.identifier)
            let passkeys = identities.passkeys.filter { $0.rpId == requestParameters.relyingPartyIdentifier }
            return passkeys.map { PickerRow(passkey: $0) } + identities.passwords(for: services).map { PickerRow(password: $0) }
        } pick: { [weak self] row in
            guard let self else { return }
            switch row.kind {
            case .password: try self.completePassword(item: row.item)
            case .passkey(let credential):
                try self.completePasskey(
                    item: row.item,
                    rpId: requestParameters.relyingPartyIdentifier,
                    credential: credential,
                    clientDataHash: requestParameters.clientDataHash
                )
            case .code: try self.completeCode(item: row.item)
            }
        }
    }

    override func prepareCredentialList(for serviceIdentifiers: [ASCredentialServiceIdentifier]) {
        show { [weak self] in
            guard let self, let identities = try self.identities() else { return [] }
            return identities.passwords(for: serviceIdentifiers.map(\.identifier)).map { PickerRow(password: $0) }
        } pick: { [weak self] row in
            try self?.completePassword(item: row.item)
        }
    }

    override func prepareOneTimeCodeCredentialList(for serviceIdentifiers: [ASCredentialServiceIdentifier]) {
        show { [weak self] in
            guard let self, let identities = try self.identities() else { return [] }
            return identities.codes(for: serviceIdentifiers.map(\.identifier)).map { PickerRow(code: $0) }
        } pick: { [weak self] row in
            try self?.completeCode(item: row.item)
        }
    }

    // MARK: 제안을 눌렀을 때

    // 잠겨 있으면 생체 인증 화면이 필요하므로 화면이 있는 쪽으로 넘긴다.
    override func provideCredentialWithoutUserInteraction(for credentialRequest: any ASCredentialRequest) {
        guard vault?.isOpen == true else {
            cancel(.userInteractionRequired)
            return
        }
        perform(credentialRequest)
    }

    override func prepareInterfaceToProvideCredential(for credentialRequest: any ASCredentialRequest) {
        showUnlock { [weak self] in self?.perform(credentialRequest) }
    }

    override func prepareInterface(forPasskeyRegistration registrationRequest: any ASCredentialRequest) {
        guard let request = registrationRequest as? ASPasskeyCredentialRequest,
            let identity = request.credentialIdentity as? ASPasskeyCredentialIdentity
        else {
            cancel(.failed)
            return
        }
        showUnlock { [weak self] in
            do {
                try self?.register(identity: identity, request: request)
            } catch {
                self?.cancel(.failed)
            }
        }
    }

    override func prepareInterfaceForExtensionConfiguration() {
        host(
            ProviderConfiguredView { [weak self] in
                self?.extensionContext.completeExtensionConfigurationRequest()
            }
        )
    }

    // MARK: 값 넘기기

    private func perform(_ request: any ASCredentialRequest) {
        do {
            switch request {
            case let passkey as ASPasskeyCredentialRequest:
                guard let identity = passkey.credentialIdentity as? ASPasskeyCredentialIdentity else { throw ProviderError.unknown }
                try completePasskey(
                    item: identity.recordIdentifier ?? "",
                    rpId: identity.relyingPartyIdentifier,
                    credential: identity.credentialID,
                    clientDataHash: passkey.clientDataHash
                )
            case let code as ASOneTimeCodeCredentialRequest:
                try completeCode(item: code.credentialIdentity.recordIdentifier ?? "")
            case let password as ASPasswordCredentialRequest:
                try completePassword(item: password.credentialIdentity.recordIdentifier ?? "")
            default:
                throw ProviderError.unknown
            }
        } catch {
            cancel(.credentialIdentityNotFound)
        }
    }

    private func completePassword(item: String) throws {
        let output = try open().run("autofill.provider-password", input: ["item": item]).output
        let value = try decoder.decode(PasswordOutput.self, from: output)
        extensionContext.completeRequest(
            withSelectedCredential: ASPasswordCredential(user: value.user, password: value.password),
            completionHandler: nil
        )
    }

    private func completeCode(item: String) throws {
        let output = try open().run("item.otp-code", input: ["id": item]).output
        let value = try decoder.decode(CodeOutput.self, from: output)
        extensionContext.completeOneTimeCodeRequest(using: ASOneTimeCodeCredential(code: value.code), completionHandler: nil)
    }

    private func completePasskey(item: String, rpId: String, credential: Data, clientDataHash: Data) throws {
        let input = PasskeyGet(rpId: rpId, clientDataHash: clientDataHash.base64URL, credential: credential.base64URL)
        let output = try open().run("autofill.passkey-get", input: input).output
        let response = try decoder.decode(PasskeyOutput.self, from: output).credential.response
        guard let authenticatorData = Data(base64URL: response.authenticatorData),
            let signature = Data(base64URL: response.signature ?? ""),
            let userHandle = Data(base64URL: response.userHandle ?? "")
        else { throw ProviderError.unknown }
        extensionContext.completeAssertionRequest(
            using: ASPasskeyAssertionCredential(
                userHandle: userHandle,
                relyingParty: rpId,
                signature: signature,
                clientDataHash: clientDataHash,
                authenticatorData: authenticatorData,
                credentialID: credential
            ),
            completionHandler: nil
        )
    }

    private func register(identity: ASPasskeyCredentialIdentity, request: ASPasskeyCredentialRequest) throws {
        let algorithms = request.supportedAlgorithms.map { Int($0.rawValue) }
        let input = PasskeyCreate(
            rp: .init(id: identity.relyingPartyIdentifier, name: identity.relyingPartyIdentifier),
            user: .init(id: identity.userHandle.base64URL, name: identity.userName, displayName: identity.userName),
            clientDataHash: request.clientDataHash.base64URL,
            algorithms: algorithms
        )
        let vault = try open()
        let output = try vault.run("autofill.passkey-create", input: input).output
        let created = try decoder.decode(PasskeyOutput.self, from: output).credential
        guard let id = Data(base64URL: created.id), let attestation = Data(base64URL: created.response.attestationObject ?? "") else {
            throw ProviderError.unknown
        }
        extensionContext.completeRegistrationRequest(
            using: ASPasskeyRegistrationCredential(
                relyingParty: identity.relyingPartyIdentifier,
                clientDataHash: request.clientDataHash,
                credentialID: id,
                attestationObject: attestation
            ),
            completionHandler: nil
        )
        Task { await CredentialIdentities.refresh(from: vault.engine) }
    }

    // MARK: 사이트가 알려 주는 변경(Signal API)

    override func reportUnknownPublicKeyCredential(forRelyingParty relyingParty: String, credentialID: Data) {
        vault?.report(.unknown(rpId: relyingParty, credential: credentialID))
        refreshIdentities()
    }

    override func reportAllAcceptedPublicKeyCredentials(
        forRelyingParty relyingParty: String,
        userHandle: Data,
        acceptedCredentialIDs: [Data]
    ) {
        vault?.report(.accepted(rpId: relyingParty, userHandle: userHandle, credentials: acceptedCredentialIDs))
        refreshIdentities()
    }

    override func reportPublicKeyCredentialUpdate(forRelyingParty relyingParty: String, userHandle: Data, newName: String) {
        vault?.report(.rename(rpId: relyingParty, userHandle: userHandle, name: newName))
        refreshIdentities()
    }

    private func refreshIdentities() {
        guard let vault, vault.isOpen else { return }
        Task { await CredentialIdentities.refresh(from: vault.engine) }
    }

    // MARK: 화면

    private func open() throws -> SharedVault {
        guard let vault else { throw SharedVaultError.noAppGroup }
        try vault.open(reason: "Vault 열기")
        return vault
    }

    private func identities() throws -> ProviderIdentities? {
        try ProviderIdentities.load(from: open().engine)
    }

    private func show(rows: @escaping @MainActor () throws -> [PickerRow], pick: @escaping @MainActor (PickerRow) throws -> Void) {
        let loaded = (try? rows()) ?? []
        host(
            CredentialPickerView(
                rows: loaded,
                pick: { [weak self] row in
                    do { try pick(row) } catch { self?.cancel(.failed) }
                },
                cancel: { [weak self] in self?.cancel(.userCanceled) }
            )
        )
    }

    private func showUnlock(then next: @escaping @MainActor () -> Void) {
        do {
            _ = try open()
            next()
        } catch {
            cancel(.userCanceled)
        }
    }

    private func cancel(_ code: ASExtensionError.Code) {
        extensionContext.cancelRequest(withError: ASExtensionError(code))
    }

    private func host(_ view: some View) {
        #if os(macOS)
        let hosting = NSHostingView(rootView: view)
        hosting.translatesAutoresizingMaskIntoConstraints = false
        self.view.subviews.forEach { $0.removeFromSuperview() }
        self.view.addSubview(hosting)
        NSLayoutConstraint.activate([
            hosting.leadingAnchor.constraint(equalTo: self.view.leadingAnchor),
            hosting.trailingAnchor.constraint(equalTo: self.view.trailingAnchor),
            hosting.topAnchor.constraint(equalTo: self.view.topAnchor),
            hosting.bottomAnchor.constraint(equalTo: self.view.bottomAnchor),
        ])
        #else
        let hosting = UIHostingController(rootView: view)
        children.forEach { $0.removeFromParent() }
        addChild(hosting)
        hosting.view.frame = self.view.bounds
        hosting.view.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        self.view.addSubview(hosting.view)
        hosting.didMove(toParent: self)
        #endif
    }
}

enum ProviderAppGroup {
    // 맥 앱과 같은 값을 Info.plist에서 읽는다. 맥은 팀 ID 접두사 그룹을 쓴다.
    static var identifier: String {
        Bundle.main.object(forInfoDictionaryKey: "VaultAppGroup") as? String ?? "group.me.rhseung.vault"
    }
}

enum ProviderError: Error {
    case unknown
}

private struct PasswordOutput: Decodable {
    let user: String
    let password: String
}

private struct CodeOutput: Decodable {
    let code: String
}

private struct PasskeyGet: Encodable {
    let rpId: String
    let clientDataHash: String
    let credential: String

    enum CodingKeys: String, CodingKey {
        case rpId = "rp_id"
        case clientDataHash = "client_data_hash"
        case credential
    }
}

private struct PasskeyCreate: Encodable {
    struct Rp: Encodable {
        let id: String
        let name: String
    }

    struct User: Encodable {
        let id: String
        let name: String
        let displayName: String

        enum CodingKeys: String, CodingKey {
            case id, name
            case displayName = "display_name"
        }
    }

    let rp: Rp
    let user: User
    let clientDataHash: String
    let algorithms: [Int]

    enum CodingKeys: String, CodingKey {
        case rp, user, algorithms
        case clientDataHash = "client_data_hash"
    }
}

private struct PasskeyOutput: Decodable {
    struct Credential: Decodable {
        struct Response: Decodable {
            let authenticatorData: String
            let signature: String?
            let userHandle: String?
            let attestationObject: String?
        }

        let id: String
        let response: Response
    }

    let credential: Credential
}
