import Foundation

public struct VaultError: Error, Equatable, Sendable {
    public let code: String
    public let message: String
    public let approvalID: String?

    public init(code: String, message: String, approvalID: String? = nil) {
        self.code = code
        self.message = message
        self.approvalID = approvalID
    }
}

public enum Vault {
    // vault CLI와 같은 목록이다. crates/core의 AGENT_VARS가 바뀌면 같이 바꾼다(cargo test가 확인한다).
    static let agentVars: [(String, String)] = [
        ("CLAUDECODE", "claude-code"),
        ("CODEX_SANDBOX", "codex"),
        ("CURSOR_AGENT", "cursor"),
        ("GEMINI_CLI", "gemini"),
    ]

    public static func socketPath(environment: [String: String] = ProcessInfo.processInfo.environment) -> String {
        if let path = environment["VAULT_SOCKET"], !path.isEmpty {
            return path
        }
        let home = environment["HOME"] ?? NSHomeDirectory()
        return (home as NSString).appendingPathComponent(".vault/vaultd.sock")
    }

    public static func caller(environment: [String: String] = ProcessInfo.processInfo.environment) -> [String: String] {
        if let (_, name) = agentVars.first(where: { environment[$0.0] != nil }) {
            return ["caller": "agent", "name": name]
        }
        return ["caller": "human"]
    }

    static func request(reference: String, caller: [String: String]) throws -> Data {
        let body: [String: Any] = ["op": "ref.read", "input": ["ref": reference], "caller": caller]
        var data = try JSONSerialization.data(withJSONObject: body)
        data.append(0x0A)
        return data
    }

    static func value(from reply: Data) throws -> String {
        guard let object = try? JSONSerialization.jsonObject(with: reply) as? [String: Any] else {
            throw VaultError(code: "internal", message: "vaultd sent a malformed reply")
        }
        if let ok = object["ok"] as? [String: Any], let value = ok["value"] as? String {
            return value
        }
        if let error = object["error"] as? [String: Any] {
            throw VaultError(code: error["code"] as? String ?? "internal", message: error["message"] as? String ?? "")
        }
        if let ask = object["needs-approval"] as? [String: Any] {
            throw VaultError(
                code: "needs-approval",
                message: ask["message"] as? String ?? "",
                approvalID: ask["id"] as? String
            )
        }
        throw VaultError(code: "internal", message: "vaultd returned no value")
    }

    public static func resolve(
        _ reference: String,
        socket: String? = nil,
        environment: [String: String] = ProcessInfo.processInfo.environment
    ) throws -> String {
        let path = socket ?? socketPath(environment: environment)
        let request = try request(reference: reference, caller: caller(environment: environment))
        let reply = try UnixSocket.exchange(path: path, request: request)
        return try value(from: reply)
    }
}

enum UnixSocket {
    static func exchange(path: String, request: Data) throws -> Data {
        let unavailable = VaultError(code: "unavailable", message: "vaultd is not running")
        let fd = socket(AF_UNIX, SOCK_STREAM, 0)
        guard fd >= 0 else { throw unavailable }
        defer { close(fd) }
        var address = sockaddr_un()
        address.sun_family = sa_family_t(AF_UNIX)
        let bytes = Array(path.utf8)
        guard bytes.count < MemoryLayout.size(ofValue: address.sun_path) else { throw unavailable }
        withUnsafeMutableBytes(of: &address.sun_path) { buffer in
            buffer.copyBytes(from: bytes)
        }
        let connected = withUnsafePointer(to: &address) {
            $0.withMemoryRebound(to: sockaddr.self, capacity: 1) {
                connect(fd, $0, socklen_t(MemoryLayout<sockaddr_un>.size))
            }
        }
        guard connected == 0 else { throw unavailable }
        let sent = request.withUnsafeBytes { write(fd, $0.baseAddress, $0.count) }
        guard sent == request.count else { throw unavailable }
        var reply = Data()
        var chunk = [UInt8](repeating: 0, count: 65536)
        while !reply.contains(0x0A) {
            let count = read(fd, &chunk, chunk.count)
            if count <= 0 { break }
            reply.append(contentsOf: chunk[0..<count])
        }
        if let end = reply.firstIndex(of: 0x0A) {
            reply = reply[reply.startIndex..<end]
        }
        return reply
    }
}
