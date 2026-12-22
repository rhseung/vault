#if !os(watchOS)
import AuthenticationServices
import Foundation
import VaultCore

// 코어 autofill.provider-identities를 시스템 자동완성 목록 형태로 바꾼다. 비밀번호와 키는 들어가지 않는다.
public struct ProviderIdentities: Decodable, Equatable, Sendable {
    public struct Password: Decodable, Equatable, Sendable {
        public let item: String
        public let service: String
        public let match: String
        public let site: String
        public let user: String
    }

    public struct Passkey: Decodable, Equatable, Sendable {
        public let item: String
        public let rpId: String
        public let user: String
        public let credentialId: String
        public let userHandle: String
    }

    public struct Code: Decodable, Equatable, Sendable {
        public let item: String
        public let service: String
        public let match: String
        public let site: String
        public let label: String
    }

    public let passwords: [Password]
    public let passkeys: [Passkey]
    public let codes: [Code]

    public static func load(from engine: VaultEngine) throws -> ProviderIdentities {
        let decoder = JSONDecoder()
        decoder.keyDecodingStrategy = .convertFromSnakeCase
        let output = try engine.run("autofill.provider-identities", input: [String: String]()).output
        return try decoder.decode(ProviderIdentities.self, from: output)
    }

    // 확장이 받는 서비스 식별자(도메인이나 URL)에 맞는 것만 고른다. 항목 웹사이트에 정한 일치 방식을 따른다.
    // 한 항목에 웹사이트가 여럿이면 함께 맞을 수 있어 항목마다 하나만 남긴다.
    public func passwords(for services: [String]) -> [Password] {
        var seen = Set<String>()
        return passwords.filter { password in
            services.contains { Self.matches($0, password.site, match: password.match) } && seen.insert(password.item).inserted
        }
    }

    public func codes(for services: [String]) -> [Code] {
        var seen = Set<String>()
        return codes.filter { code in
            services.contains { Self.matches($0, code.site, match: code.match) } && seen.insert(code.item).inserted
        }
    }

    // 판정은 코어 urls가 한다. 확장과 같은 공유 도메인 목록과 일치 방식을 따른다.
    static func matches(_ identifier: String, _ site: String, match: String) -> Bool {
        urlMatches(saved: site, mode: match, page: identifier)
    }

    private static func type(_ match: String) -> ASCredentialServiceIdentifier.IdentifierType {
        match == "domain" ? .domain : .URL
    }

    var credentialIdentities: [any ASCredentialIdentity] {
        var out: [any ASCredentialIdentity] = []
        for password in passwords {
            let service = ASCredentialServiceIdentifier(identifier: password.service, type: Self.type(password.match))
            out.append(ASPasswordCredentialIdentity(serviceIdentifier: service, user: password.user, recordIdentifier: password.item))
        }
        for passkey in passkeys {
            guard let id = Data(base64URL: passkey.credentialId), let handle = Data(base64URL: passkey.userHandle) else { continue }
            out.append(
                ASPasskeyCredentialIdentity(
                    relyingPartyIdentifier: passkey.rpId,
                    userName: passkey.user,
                    credentialID: id,
                    userHandle: handle,
                    recordIdentifier: passkey.item
                )
            )
        }
        for code in codes {
            let service = ASCredentialServiceIdentifier(identifier: code.service, type: Self.type(code.match))
            out.append(ASOneTimeCodeCredentialIdentity(serviceIdentifier: service, label: code.label, recordIdentifier: code.item))
        }
        return out
    }
}

public enum CredentialIdentities {
    // 잠금을 풀거나 동기화한 뒤 부른다. 시스템 설정에서 Vault를 켜지 않았으면 아무것도 하지 않는다.
    public static func refresh(from engine: VaultEngine) async {
        let store = ASCredentialIdentityStore.shared
        guard await store.state().isEnabled, let identities = try? ProviderIdentities.load(from: engine) else { return }
        try? await store.replaceCredentialIdentities(identities.credentialIdentities)
    }

    public static func isEnabled() async -> Bool {
        await ASCredentialIdentityStore.shared.state().isEnabled
    }
}

extension Data {
    public init?(base64URL text: String) {
        var base64 = text.replacingOccurrences(of: "-", with: "+").replacingOccurrences(of: "_", with: "/")
        while !base64.count.isMultiple(of: 4) { base64.append("=") }
        self.init(base64Encoded: base64)
    }

    public var base64URL: String {
        var text = base64EncodedString()
        for (old, replacement) in [("+", "-"), ("/", "_"), ("=", "")] {
            text = text.replacingOccurrences(of: old, with: replacement)
        }
        return text
    }
}
#endif
