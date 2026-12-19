#if os(macOS)
import Foundation
import Observation
import VaultKit

public struct SSHKey: Identifiable, Equatable, Sendable {
    public let id: String
    public let title: String
    public let algorithm: String
    public let blob: String
    public let fingerprint: String
    public let comment: String

    init?(_ value: JSONValue) {
        guard let id = value["item"]?.string, let blob = value["key"]?.string else { return nil }
        self.id = id
        self.blob = blob
        title = value["title"]?.string ?? ""
        fingerprint = value["fingerprint"]?.string ?? ""
        comment = value["comment"]?.string ?? ""
        algorithm = Self.algorithm(blob) ?? "ssh"
    }

    // authorized_keys 한 줄. 공개키라 복사해도 된다.
    public var publicKeyLine: String {
        [algorithm, blob, comment].filter { !$0.isEmpty }.joined(separator: " ")
    }

    var kind: String {
        switch algorithm {
        case "ssh-ed25519": "Ed25519"
        case "ssh-rsa": "RSA"
        case let name where name.hasPrefix("ecdsa-sha2-"): "ECDSA " + name.dropFirst("ecdsa-sha2-".count).uppercased()
        default: algorithm
        }
    }

    // 공개키 바이트는 길이(4바이트 빅엔디언) 다음에 알고리즘 이름으로 시작한다.
    static func algorithm(_ blob: String) -> String? {
        guard let data = Data(base64Encoded: blob), data.count > 4 else { return nil }
        let bytes = [UInt8](data)
        let length = bytes[0..<4].reduce(0) { $0 << 8 | Int($1) }
        guard length > 0, 4 + length <= bytes.count else { return nil }
        return String(bytes: bytes[4..<(4 + length)], encoding: .utf8)
    }
}

@MainActor
@Observable
public final class DeveloperModel {
    public private(set) var keys: [SSHKey] = []
    public private(set) var unavailable = false
    public private(set) var locked = false
    public let agentSocket: String
    private let call: @MainActor (String, JSONValue) throws -> JSONValue
    private let copier: @MainActor (String) -> Void

    public convenience init(client: DaemonClient = DaemonClient(), copier: @escaping @MainActor (String) -> Void) {
        let home = FileManager.default.homeDirectoryForCurrentUser.path
        self.init(agentSocket: home + "/.vault/ssh-agent.sock", copier: copier) { op, input in
            try client.call(op, input: input)
        }
    }

    init(
        agentSocket: String,
        copier: @escaping @MainActor (String) -> Void,
        call: @escaping @MainActor (String, JSONValue) throws -> JSONValue
    ) {
        self.agentSocket = agentSocket
        self.copier = copier
        self.call = call
    }

    public func refresh() {
        do {
            let status = try call("daemon.status", .object([:]))
            locked = status["locked"]?.bool ?? true
            unavailable = false
            guard !locked else {
                keys = []
                return
            }
            keys = (try call("daemon.ssh.keys", .object([:]))["keys"]?.array ?? []).compactMap(SSHKey.init)
        } catch {
            unavailable = true
            keys = []
        }
    }

    var socketDisplay: String {
        let home = FileManager.default.homeDirectoryForCurrentUser.path
        return agentSocket.hasPrefix(home) ? "~" + agentSocket.dropFirst(home.count) : agentSocket
    }

    var shellLine: String { "export SSH_AUTH_SOCK=\(socketDisplay)" }

    static func gitSetup(_ key: SSHKey) -> String {
        let quoted = key.title.contains(" ") ? "\"\(key.title)\"" : key.title
        return "vault ssh git-setup \(quoted)"
    }

    static let commands: [(label: String, command: String)] = [
        ("SSH 에이전트", "vault ssh agent"),
        ("Claude Code 연결", "vault agent setup claude-code"),
        ("MCP 서버", "vault mcp"),
        ("셸 훅", "eval \"$(vault activate zsh)\""),
    ]

    func copy(_ text: String) {
        copier(text)
    }
}
#endif
