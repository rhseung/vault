import Foundation
import VaultKit

public struct FavoriteNetwork: Sendable, Equatable {
    public let id: String
    public let title: String
    public let network: WiFiNetwork
}

public struct FavoriteValue: Sendable, Equatable {
    public let id: String
    public let title: String
    public let label: String
    public let value: String
}

extension ItemsModel {
    // 워치는 즐겨찾기만 받는다. 손목에서 볼 만한 짧은 값은 계좌 번호와 카드 번호뿐이다.
    private static let shortValues: [String: (field: String, label: String)] = [
        "bank-account": ("number", "계좌 번호"),
        "card": ("number", "카드 번호"),
    ]

    private var favorites: [ItemSummary] {
        summaries.values
            .filter { $0.favorite && $0.trashedMs == nil }
            .sorted { $0.title.localizedStandardCompare($1.title) == .orderedAscending }
    }

    public func favoriteNetworks() -> [FavoriteNetwork] {
        favorites.filter { $0.type == "wifi" }.compactMap { item in
            guard let ssid = revealField("ssid", of: item.id), !ssid.isEmpty,
                let password = wifiPassword(of: item.id, approved: false)
            else { return nil }
            let network = WiFiNetwork(
                ssid: ssid,
                password: password,
                security: revealField("security", of: item.id) ?? "",
                hidden: revealField("hidden", of: item.id) == "true"
            )
            return FavoriteNetwork(id: item.id, title: item.title, network: network)
        }
    }

    public func favoriteValues() -> [FavoriteValue] {
        favorites.compactMap { item in
            guard let short = Self.shortValues[item.type], let value = revealField(short.field, of: item.id), !value.isEmpty else {
                return nil
            }
            return FavoriteValue(id: item.id, title: item.title, label: short.label, value: value)
        }
    }
}
