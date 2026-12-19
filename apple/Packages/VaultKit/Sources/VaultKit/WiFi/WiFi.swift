import Foundation

#if os(macOS)
import CoreWLAN
#elseif os(iOS) || os(watchOS)
import NetworkExtension
#endif

public struct WiFiNetwork: Codable, Sendable, Equatable {
    public var ssid: String
    public var password: String
    public var security: String
    public var hidden: Bool

    public init(ssid: String, password: String, security: String, hidden: Bool = false) {
        self.ssid = ssid
        self.password = password
        self.security = security
        self.hidden = hidden
    }
}

extension WiFiNetwork: CustomStringConvertible, CustomDebugStringConvertible {
    public var description: String { "WiFiNetwork(\(ssid))" }
    public var debugDescription: String { description }
}

public struct WiFiImportResult: Decodable, Sendable, Equatable {
    public var created: [String]
    public var updated: [String]
    public var unchanged: Int
    public var unreadable: Int
}

public enum WiFiError: Error, Equatable {
    case noInterface
    case notFound(String)
    case keychain(Int32)
    case unsupported
}

public enum WiFi {
    struct ImportInput: Encodable {
        var networks: [WiFiNetwork] = []
        var qr: [String] = []
        var place: String?
    }

    public static func importNetworks(
        _ networks: [WiFiNetwork],
        qr: [String] = [],
        place: String? = nil,
        engine: VaultEngine
    ) throws -> (OpResult, WiFiImportResult) {
        let result = try engine.run("item.wifi-import", input: ImportInput(networks: networks, qr: qr, place: place))
        return (result, try JSONDecoder().decode(WiFiImportResult.self, from: result.output))
    }

    // CWSecurity 원시값. 케이스 이름이 SDK마다 달라 숫자로 맞춘다.
    static func securityName(rawValue: Int) -> String {
        switch rawValue {
        case 0, 14, 15: "none"
        case 1, 6: "wep"
        case 2, 3: "wpa"
        case 11, 13: "wpa3"
        default: "wpa2"
        }
    }
}

#if os(macOS)
extension WiFi {
    // 맥에 저장된 Wi-Fi 목록. SSID를 읽으려면 위치 접근 권한이 있어야 한다.
    public static func savedSSIDs() throws -> [(ssid: String, security: String)] {
        guard let interface = CWWiFiClient.shared().interface() else { throw WiFiError.noInterface }
        let profiles = interface.configuration()?.networkProfiles.array as? [CWNetworkProfile] ?? []
        return profiles.compactMap { profile in
            guard let ssid = profile.ssid else { return nil }
            return (ssid, securityName(rawValue: profile.security.rawValue))
        }
    }

    // 시스템 키체인 항목이라 macOS가 SSID마다 관리자 암호를 묻는다. 사용자가 고른 것만 읽는다.
    public static func keychainNetwork(ssid: String, security: String) throws -> WiFiNetwork {
        var password: NSString?
        let status = CWKeychainFindWiFiPassword(.system, Data(ssid.utf8), &password)
        guard status == errSecSuccess, let password else { throw WiFiError.keychain(status) }
        return WiFiNetwork(ssid: ssid, password: password as String, security: security)
    }

    public static func join(_ network: WiFiNetwork) throws {
        guard let interface = CWWiFiClient.shared().interface() else { throw WiFiError.noInterface }
        let found = try interface.scanForNetworks(withSSID: Data(network.ssid.utf8))
        guard let target = found.first else { throw WiFiError.notFound(network.ssid) }
        try interface.associate(to: target, password: network.security == "none" ? nil : network.password)
    }
}
#elseif os(iOS) || os(watchOS)
extension WiFi {
    // 시스템이 연결 허락을 묻는다. 이미 붙어 있으면 성공으로 본다.
    public static func join(_ network: WiFiNetwork) async throws {
        let configuration: NEHotspotConfiguration
        if network.security == "none" {
            configuration = NEHotspotConfiguration(ssid: network.ssid)
        } else {
            configuration = NEHotspotConfiguration(ssid: network.ssid, passphrase: network.password, isWEP: network.security == "wep")
        }
        configuration.joinOnce = true
        configuration.hidden = network.hidden
        do {
            try await NEHotspotConfigurationManager.shared.apply(configuration)
        } catch {
            let error = error as NSError
            guard error.domain == NEHotspotConfigurationErrorDomain,
                error.code == NEHotspotConfigurationError.alreadyAssociated.rawValue
            else { throw error }
        }
    }
}
#endif
