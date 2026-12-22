#if os(macOS)
import AppKit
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

// vault mcp나 CLI로 데몬을 부른 에이전트. 데몬이 켜진 동안만 기억한다.
public struct ConnectedAgent: Identifiable, Equatable, Sendable {
    public var id: String { name }
    public let name: String
    public let lastSeen: Date
    public let calls: Int
    public let lastOp: String

    init?(_ value: JSONValue) {
        guard let name = value["name"]?.string, let last = value["last_ms"]?.number else { return nil }
        self.name = name
        lastSeen = Date(timeIntervalSince1970: last / 1000)
        calls = Int(value["calls"]?.number ?? 0)
        lastOp = value["last_op"]?.string ?? ""
    }

    // 5분 안에 부른 에이전트는 지금 붙어 있는 것으로 본다. MCP 서버는 도구를 부를 때만 데몬에 닿는다.
    func isActive(at now: Date) -> Bool {
        now.timeIntervalSince(lastSeen) < 5 * 60
    }
}

public struct DeveloperCommand: Sendable {
    public enum Run: Sendable {
        case terminal
        case zshrc
    }

    public let label: String
    public let command: String
    public let run: Run?
}

@MainActor
@Observable
public final class DeveloperModel {
    public private(set) var keys: [SSHKey] = []
    public private(set) var agents: [ConnectedAgent] = []
    public private(set) var refreshedAt = Date.distantPast
    public private(set) var unavailable = false
    public private(set) var locked = false
    public private(set) var hookInstalled = false
    public private(set) var agentAtLogin = false
    public internal(set) var projects: [Project] = []
    public internal(set) var projectProblem: String?
    public var selectedProject: Project.ID?
    public let agentSocket: String
    private let loginAgent: AgentAtLogin
    private let zshrc: URL
    let call: @MainActor (String, JSONValue) throws -> JSONValue
    private let copier: @MainActor (String) -> Void
    private let clock: @MainActor () -> Date
    private let terminal: @MainActor (String) -> Void

    public convenience init(client: DaemonClient = DaemonClient(), copier: @escaping @MainActor (String) -> Void) {
        let home = FileManager.default.homeDirectoryForCurrentUser
        self.init(
            agentSocket: home.path + "/.vault/ssh-agent.sock",
            zshrc: home.appendingPathComponent(".zshrc"),
            copier: copier,
            terminal: Self.openInTerminal,
            loginAgent: .system
        ) { op, input in
            try client.call(op, input: input)
        }
    }

    init(
        agentSocket: String,
        zshrc: URL,
        copier: @escaping @MainActor (String) -> Void,
        terminal: @escaping @MainActor (String) -> Void = { _ in },
        loginAgent: AgentAtLogin = .off,
        clock: @escaping @MainActor () -> Date = { Date() },
        call: @escaping @MainActor (String, JSONValue) throws -> JSONValue
    ) {
        self.agentSocket = agentSocket
        self.zshrc = zshrc
        self.copier = copier
        self.clock = clock
        self.terminal = terminal
        self.loginAgent = loginAgent
        self.call = call
    }

    public func setAgentAtLogin(_ enabled: Bool) {
        try? loginAgent.set(enabled)
        agentAtLogin = loginAgent.get()
    }

    public func refresh() {
        refreshedAt = clock()
        agentAtLogin = loginAgent.get()
        hookInstalled = (try? String(contentsOf: zshrc, encoding: .utf8))?.contains(Self.shellHook) ?? false
        do {
            let status = try call("daemon.status", .object([:]))
            locked = status["locked"]?.bool ?? true
            unavailable = false
            agents = (try? call("daemon.agents", .object([:]))["agents"]?.array ?? [])?.compactMap(ConnectedAgent.init) ?? []
            loadProjects()
            guard !locked else {
                keys = []
                return
            }
            keys = (try call("daemon.ssh.keys", .object([:]))["keys"]?.array ?? []).compactMap(SSHKey.init)
        } catch {
            unavailable = true
            keys = []
            agents = []
            projects = []
        }
    }

    func seen(_ agent: ConnectedAgent) -> String {
        if agent.isActive(at: refreshedAt) { return "연결됨" }
        let formatter = RelativeDateTimeFormatter()
        formatter.locale = Locale(identifier: "ko_KR")
        formatter.unitsStyle = .full
        return formatter.localizedString(for: agent.lastSeen, relativeTo: refreshedAt)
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

    static let shellHook = "eval \"$(vault activate zsh)\""

    // MCP 서버는 에이전트가 stdio로 띄우는 것이라 터미널에서 실행할 이유가 없다.
    static let commands: [DeveloperCommand] = [
        DeveloperCommand(label: "SSH 에이전트", command: "vault ssh agent", run: .terminal),
        DeveloperCommand(label: "Claude Code 연결", command: "vault agent setup claude-code", run: .terminal),
        DeveloperCommand(label: "MCP 서버", command: "vault mcp", run: nil),
        DeveloperCommand(label: "셸 훅", command: shellHook, run: .zshrc),
    ]

    func copy(_ text: String) {
        copier(text)
    }

    func run(_ entry: DeveloperCommand) {
        switch entry.run {
        case .terminal: terminal(entry.command)
        case .zshrc: installShellHook()
        case nil: break
        }
    }

    // 새 셸에서 eval해 봐야 그 셸만 켜지므로 셸 훅은 ~/.zshrc에 한 줄 더한다.
    func installShellHook() {
        let current = (try? String(contentsOf: zshrc, encoding: .utf8)) ?? ""
        if !current.contains(Self.shellHook) {
            let separator = current.isEmpty || current.hasSuffix("\n") ? "" : "\n"
            try? (current + separator + Self.shellHook + "\n").write(to: zshrc, atomically: true, encoding: .utf8)
        }
        hookInstalled = (try? String(contentsOf: zshrc, encoding: .utf8))?.contains(Self.shellHook) ?? false
    }

    // .command 파일은 사용자가 고른 기본 터미널 앱이 로그인 셸로 연다.
    static func openInTerminal(_ command: String) {
        let script = FileManager.default.temporaryDirectory.appendingPathComponent("vault-\(UUID().uuidString).command")
        let body = "#!/bin/zsh -l\nrm -f \"$0\"\n\(command)\n"
        do {
            try body.write(to: script, atomically: true, encoding: .utf8)
            try FileManager.default.setAttributes([.posixPermissions: 0o700], ofItemAtPath: script.path)
        } catch {
            return
        }
        NSWorkspace.shared.open(script)
    }
}
#endif

public struct AgentAtLogin: Sendable {
    let get: @Sendable @MainActor () -> Bool
    let set: @Sendable @MainActor (Bool) throws -> Void

    static let off = AgentAtLogin(get: { false }, set: { _ in })

    #if os(macOS)
    static let system = AgentAtLogin(get: { SSHAgentService.isEnabled }, set: { try SSHAgentService.setEnabled($0) })
    #else
    static let system = off
    #endif
}
