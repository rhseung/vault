#if os(macOS)
import Darwin
import Foundation
import VaultCore

public struct BrowserBridge: Sendable {
    let client: DaemonClient

    public init(client: DaemonClient = DaemonClient(socketPath: BrowserBridge.socketPath())) {
        self.client = client
    }

    // 샌드박스 안에서는 homeDirectoryForCurrentUser가 컨테이너를 가리켜 실제 홈의 소켓을 찾지 못한다.
    public static func socketPath() -> String {
        guard let entry = getpwuid(getuid()), let home = entry.pointee.pw_dir else {
            return FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent(".vault/vaultd.sock").path
        }
        return String(cString: home) + "/.vault/vaultd.sock"
    }

    public func handle(_ message: Data) -> Data {
        guard let text = String(bytes: message, encoding: .utf8) else {
            return Self.error("input", "message is not UTF-8")
        }
        let route = browserRoute(message: text)
        if let reply = route.reply {
            return Data(reply.utf8)
        }
        guard let request = route.request else {
            return Self.error("internal", "unroutable message")
        }
        var line = Data(request.utf8)
        line.append(0x0A)
        do {
            return try client.relay(line)
        } catch {
            return Self.error("app-off", "Vault is not running")
        }
    }

    static func error(_ code: String, _ message: String) -> Data {
        let body = JSONValue.object(["error": .object(["code": .string(code), "message": .string(message)])])
        return (try? JSONEncoder().encode(body)) ?? Data()
    }
}
#endif
