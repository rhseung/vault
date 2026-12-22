import Foundation
import VaultKit

extension ItemsModel {
    public func wifiNetwork(approved: Bool = false) -> WiFiNetwork? {
        guard let detail, detail.type == "wifi", let ssid = revealField("ssid", of: detail.id), !ssid.isEmpty,
            let password = wifiPassword(of: detail.id, approved: approved)
        else { return nil }
        return WiFiNetwork(
            ssid: ssid,
            password: password,
            security: revealField("security", of: detail.id) ?? "",
            hidden: revealField("hidden", of: detail.id) == "true"
        )
    }

    // QR에는 비밀번호가 들어 있어 사용자가 보기를 누를 때만 만든다.
    public func wifiQR(approved: Bool = false) -> String? {
        guard let detail, detail.type == "wifi",
            let result = try? engine.run("item.wifi-qr", input: WiFiQRInput(id: detail.id), approved: approved)
        else { return nil }
        return (try? decoder.decode(WiFiQROutput.self, from: result.output))?.payload
    }

    // 비밀번호 칸이 없는 개방형 네트워크는 빈 비밀번호다. 칸이 있는데 확인 없이 읽지 못하면 nil이다.
    func wifiPassword(of id: String, approved: Bool) -> String? {
        if let value = revealField("password", of: id, approved: approved) { return value }
        return needsReauth("password", of: id) ? nil : ""
    }

    // Wi-Fi 비밀번호에 "볼 때 다시 확인"을 켰으면 확인을 거친 뒤 action을 부른다.
    func withWiFiPassword(_ reason: String, then action: @escaping @MainActor (Bool) -> Void) {
        guard let field = detail?.fields.first(where: { $0.id == "password" }) else {
            action(false)
            return
        }
        reauthenticated(field, reason, then: action)
    }

    // 고른 네트워크를 한 번에 금고에 넣고 들어온 수를 돌려준다.
    public func importWiFi(_ networks: [WiFiNetwork]) throws -> WiFiImportResult {
        let (result, counts) = try WiFi.importNetworks(networks, engine: engine)
        record(result.effects)
        reload()
        return counts
    }
}

private struct WiFiQRInput: Encodable {
    let id: String
}

private struct WiFiQROutput: Decodable {
    let payload: String
}
