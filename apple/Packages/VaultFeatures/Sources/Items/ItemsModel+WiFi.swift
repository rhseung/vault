import Foundation
import VaultKit

extension ItemsModel {
    public func wifiNetwork() -> WiFiNetwork? {
        guard let detail, detail.type == "wifi", let ssid = revealField("ssid", of: detail.id), !ssid.isEmpty else { return nil }
        return WiFiNetwork(
            ssid: ssid,
            password: revealField("password", of: detail.id) ?? "",
            security: revealField("security", of: detail.id) ?? "",
            hidden: revealField("hidden", of: detail.id) == "true"
        )
    }

    // QR에는 비밀번호가 들어 있어 사용자가 보기를 누를 때만 만든다.
    public func wifiQR() -> String? {
        guard let detail, detail.type == "wifi",
            let result = try? engine.run("item.wifi-qr", input: WiFiQRInput(id: detail.id))
        else { return nil }
        return (try? decoder.decode(WiFiQROutput.self, from: result.output))?.payload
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
