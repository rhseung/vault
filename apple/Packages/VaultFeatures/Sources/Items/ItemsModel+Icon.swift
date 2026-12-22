import Foundation
import VaultKit

public struct IconChoices: Decodable, Equatable, Sendable {
    public let sites: [String]
    public let apps: [String]
    public let icon: String?
}

extension ItemsModel {
    func iconChoices() -> IconChoices? {
        guard let id = selection, let result = try? engine.run("item.icon-choices", input: IconChoicesInput(id: id)) else {
            return nil
        }
        return try? decoder.decode(IconChoices.self, from: result.output)
    }

    func setIcon(_ icon: String?) {
        guard let id = selection else { return }
        perform { record(try engine.run("item.edit", input: IconInput(id: id, icon: icon ?? "")).effects) }
    }
}

private struct IconChoicesInput: Encodable {
    let id: String
}

private struct IconInput: Encodable {
    let id: String
    let icon: String
}
