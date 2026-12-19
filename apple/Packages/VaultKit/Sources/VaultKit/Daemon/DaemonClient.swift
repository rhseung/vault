#if os(macOS)
import Darwin
import Foundation

public enum DaemonError: Error, Equatable {
    case unavailable
    case failed(code: String, message: String)
    case needsApproval(String)
    case malformed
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
            throw DaemonError.needsApproval(pending["message"]?.string ?? "")
        }
        throw DaemonError.malformed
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
