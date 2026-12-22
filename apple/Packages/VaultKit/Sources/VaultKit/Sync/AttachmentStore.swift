import Foundation

// 첨부파일 암호문의 로컬 사본. CloudKit에 올리는 바이트와 같고, 평문은 디스크에 두지 않는다.
public struct AttachmentStore: Sendable {
    public struct Entry: Codable, Equatable, Sendable {
        public var item: String
        public var systemFields: Data?

        public init(item: String, systemFields: Data? = nil) {
            self.item = item
            self.systemFields = systemFields
        }
    }

    public let directory: URL

    public init(directory: URL) {
        self.directory = directory
    }

    public func entry(_ id: String) -> Entry? {
        guard let data = try? Data(contentsOf: metadata(id)) else { return nil }
        return try? PropertyListDecoder().decode(Entry.self, from: data)
    }

    public func sealed(_ id: String) -> Data? {
        try? Data(contentsOf: contents(id))
    }

    public func url(_ id: String) -> URL {
        contents(id)
    }

    public func store(_ sealed: Data, entry: Entry, for id: String) throws {
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        try write(sealed, to: contents(id))
        try write(PropertyListEncoder().encode(entry), to: metadata(id))
    }

    public func store(_ entry: Entry, for id: String) throws {
        try write(PropertyListEncoder().encode(entry), to: metadata(id))
    }

    public func ids(of item: String? = nil) -> [String] {
        let names = (try? FileManager.default.contentsOfDirectory(atPath: directory.path(percentEncoded: false))) ?? []
        let ids = names.filter { $0.hasSuffix(".plist") }.map { String($0.dropLast(6)) }.sorted()
        guard let item else { return ids }
        return ids.filter { entry($0)?.item == item }
    }

    public func remove(_ id: String) {
        try? FileManager.default.removeItem(at: contents(id))
        try? FileManager.default.removeItem(at: metadata(id))
    }

    private func contents(_ id: String) -> URL {
        directory.appending(path: "\(id).sealed")
    }

    private func metadata(_ id: String) -> URL {
        directory.appending(path: "\(id).plist")
    }

    private func write(_ data: Data, to url: URL) throws {
        #if os(macOS)
        try data.write(to: url, options: .atomic)
        #else
        try data.write(to: url, options: [.atomic, .completeFileProtectionUntilFirstUserAuthentication])
        #endif
    }
}
