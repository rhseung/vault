import Foundation
import Testing

@testable import VaultKit

@Test func importsNetworksAndQrCodes() throws {
    let engine = VaultEngine(device: "test")
    let home = WiFiNetwork(ssid: "Home", password: "not-a-real-password", security: "wpa2")
    let (_, first) = try WiFi.importNetworks([home], qr: ["WIFI:T:WPA;S:Cafe;P:fake-pass;;"], engine: engine)
    #expect(first.created.count == 2)
    let (_, second) = try WiFi.importNetworks([home], engine: engine)
    #expect(second.created == [])
    #expect(second.unchanged == 1)
}

@Test func mapsCoreWlanSecurity() {
    #expect(WiFi.securityName(rawValue: 0) == "none")
    #expect(WiFi.securityName(rawValue: 1) == "wep")
    #expect(WiFi.securityName(rawValue: 4) == "wpa2")
    #expect(WiFi.securityName(rawValue: 13) == "wpa3")
}
