#if !os(watchOS)
import Foundation
import VaultCore

// 구성원이 번호를 맞춰 본 금고 키 발신자. 공개키만 담는다.
struct SenderPins {
    let file: URL

    func pinned(_ vault: String) -> PublicKeys? {
        guard let entry = load()[vault] else { return nil }
        return PublicKeys(exchange: entry.exchange, signing: entry.signing)
    }

    func pin(_ keys: PublicKeys, for vault: String) {
        var all = load()
        all[vault] = Entry(exchange: keys.exchange, signing: keys.signing)
        save(all)
    }

    func forget(_ vault: String) {
        var all = load()
        all[vault] = nil
        save(all)
    }

    private struct Entry: Codable {
        let exchange: Data
        let signing: Data
    }

    private func load() -> [String: Entry] {
        guard let data = try? Data(contentsOf: file) else { return [:] }
        return (try? PropertyListDecoder().decode([String: Entry].self, from: data)) ?? [:]
    }

    private func save(_ all: [String: Entry]) {
        try? FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
        try? PropertyListEncoder().encode(all).write(to: file, options: .atomic)
    }
}

extension SharedVaults {
    static func newVaultID() -> String {
        UUID().uuidString.replacingOccurrences(of: "-", with: "").lowercased()
    }

    static func shareKeyName(memberRecord: String) -> String {
        "sharekey-" + memberRecord.dropFirst("member-".count)
    }
}
#endif
