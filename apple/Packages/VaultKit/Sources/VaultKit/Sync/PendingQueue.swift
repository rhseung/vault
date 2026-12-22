import Foundation

// 자격 증명 확장은 수명이 짧아 CloudKit에 직접 쓰지 않는다. 봉인한 레코드를 App Group 폴더에 넣으면 본 앱이 보낸다.
public struct PendingQueue: Sendable {
    private struct Entry: Codable {
        var id: String
        var schema: UInt32
        var key: Data
        var content: Data
    }

    public let directory: URL

    public init(directory: URL) {
        self.directory = directory
    }

    public init?(appGroup: String) {
        guard let root = FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: appGroup) else { return nil }
        self.init(directory: root.appending(path: "pending", directoryHint: .isDirectory))
    }

    public func enqueue(_ item: SealedItem) throws {
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        let entry = Entry(id: item.id, schema: item.schema, key: item.key, content: item.content)
        let name = "\(Date.now.timeIntervalSince1970)-\(UUID().uuidString).plist"
        try PropertyListEncoder().encode(entry).write(to: directory.appending(path: name), options: .atomic)
    }

    // 지우지 않고 읽기만 한다. 확장이 본 앱보다 먼저 자기 변경을 다시 읽을 때 쓴다.
    public func peek(_ handle: (SealedItem) -> Void) {
        let names = (try? FileManager.default.contentsOfDirectory(atPath: directory.path(percentEncoded: false))) ?? []
        for name in names.sorted() where name.hasSuffix(".plist") {
            guard let data = try? Data(contentsOf: directory.appending(path: name)),
                let entry = try? PropertyListDecoder().decode(Entry.self, from: data)
            else { continue }
            handle(SealedItem(id: entry.id, schema: entry.schema, key: entry.key, content: entry.content))
        }
    }

    // 넘겨준 함수가 성공한 것만 지운다. 잠겨 있어 못 연 것은 다음에 다시 시도한다.
    public func drain(_ handle: (SealedItem) throws -> Void) {
        let names = (try? FileManager.default.contentsOfDirectory(atPath: directory.path(percentEncoded: false))) ?? []
        for name in names.sorted() where name.hasSuffix(".plist") {
            let url = directory.appending(path: name)
            guard let data = try? Data(contentsOf: url),
                let entry = try? PropertyListDecoder().decode(Entry.self, from: data)
            else {
                try? FileManager.default.removeItem(at: url)
                continue
            }
            let item = SealedItem(id: entry.id, schema: entry.schema, key: entry.key, content: entry.content)
            if (try? handle(item)) != nil {
                try? FileManager.default.removeItem(at: url)
            }
        }
    }
}
