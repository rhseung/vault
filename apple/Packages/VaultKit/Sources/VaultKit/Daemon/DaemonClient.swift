#if os(macOS)
import Darwin
import Foundation

public enum DaemonError: Error, Equatable {
    case unavailable
    case failed(code: String, message: String)
    case needsApproval(message: String, id: String?)
    case malformed

    // 데몬이 꺼져 있어도 앱을 열어 금고를 풀면 다시 뜨므로 잠긴 것과 같이 다룬다.
    public static func needsUnlock(_ error: any Error) -> Bool {
        switch error as? DaemonError {
        case .unavailable: true
        case .failed(let code, _): code == "locked"
        default: false
        }
    }
}

// vaultd 소켓에 JSON 한 줄을 보내고 한 줄을 받는다. 앱은 사람으로 부른다.
public struct DaemonClient: Sendable {
    public let socketPath: String

    public init(socketPath: String = FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent(".vault/vaultd.sock").path) {
        self.socketPath = socketPath
    }

    public func call(_ op: String, input: JSONValue = .object([:])) throws -> JSONValue {
        let request = JSONValue.object([
            "op": .string(op),
            "input": input,
            "caller": .object(["caller": .string("human")]),
        ])
        var line = try JSONEncoder().encode(request)
        line.append(0x0A)
        let reply = try exchange(line)
        let response = try JSONDecoder().decode(JSONValue.self, from: reply)
        if let value = response["ok"] {
            return value
        }
        if let error = response["error"] {
            throw DaemonError.failed(code: error["code"]?.string ?? "", message: error["message"]?.string ?? "")
        }
        if let pending = response["needs-approval"] {
            throw DaemonError.needsApproval(message: pending["message"]?.string ?? "", id: pending["id"]?.string)
        }
        throw DaemonError.malformed
    }

    // 승인이 필요하면 맥의 승인 패널에서 답이 올 때까지 기다렸다가 승인된 결과를 돌려준다.
    public func callApproved(_ op: String, input: JSONValue = .object([:]), timeout: Duration = .seconds(120)) async throws -> JSONValue {
        do {
            return try call(op, input: input)
        } catch DaemonError.needsApproval(let message, let id) {
            guard let id else { throw DaemonError.needsApproval(message: message, id: nil) }
            let deadline = ContinuousClock.now + timeout
            while ContinuousClock.now < deadline {
                let answer = try call("daemon.approval", input: .object(["id": .string(id)]))
                switch answer["status"]?.string {
                case "approved": return answer["result"] ?? .null
                case "pending": try await Task.sleep(for: .milliseconds(500))
                default: throw DaemonError.failed(code: "denied", message: "the request was not approved")
                }
            }
            throw DaemonError.needsApproval(message: message, id: id)
        }
    }

    public func relay(_ line: Data) throws -> Data {
        try exchange(line)
    }

    private func exchange(_ line: Data) throws -> Data {
        let socket = Darwin.socket(AF_UNIX, SOCK_STREAM, 0)
        guard socket >= 0 else { throw DaemonError.unavailable }
        defer { close(socket) }

        var address = sockaddr_un()
        address.sun_family = sa_family_t(AF_UNIX)
        let path = Array(socketPath.utf8)
        guard path.count < MemoryLayout.size(ofValue: address.sun_path) else { throw DaemonError.unavailable }
        withUnsafeMutableBytes(of: &address.sun_path) { raw in
            raw.copyBytes(from: path)
        }
        let connected = withUnsafePointer(to: &address) { pointer in
            pointer.withMemoryRebound(to: sockaddr.self, capacity: 1) { socketAddress in
                connect(socket, socketAddress, socklen_t(MemoryLayout<sockaddr_un>.size))
            }
        }
        guard connected == 0 else { throw DaemonError.unavailable }

        try line.withUnsafeBytes { raw in
            var offset = 0
            while offset < raw.count {
                let written = write(socket, raw.baseAddress?.advanced(by: offset), raw.count - offset)
                guard written > 0 else { throw DaemonError.unavailable }
                offset += written
            }
        }

        var reply = Data()
        var buffer = [UInt8](repeating: 0, count: 4096)
        while !reply.contains(0x0A) {
            let count = read(socket, &buffer, buffer.count)
            guard count > 0 else { break }
            reply.append(contentsOf: buffer[0..<count])
        }
        guard let end = reply.firstIndex(of: 0x0A) else { throw DaemonError.malformed }
        return reply[..<end]
    }
}
#endif
