#if !os(watchOS)
import CloudKit
import Foundation
import Observation

// 일회용 공유 링크(architecture.md 6.6). 암호문만 CloudKit 공개 DB에 올리고 키는 링크의 # 뒤에만 둔다.
// 링크(곧 키)는 만든 순간 한 번만 돌려주고, 여기에는 지울 때 필요한 레코드 ID, 항목 이름, 만료 시각만 남긴다.
@MainActor
@Observable
public final class ShareLinks {
    public struct Link: Identifiable, Equatable, Codable, Sendable {
        public let id: String
        public let title: String
        public let expires: Date

        public init(id: String, title: String, expires: Date) {
            self.id = id
            self.title = title
            self.expires = expires
        }
    }

    public static let page = "https://rhseung.github.io/vault/s/"
    public static let hourChoices = [1, 24, 24 * 7, 24 * 30]

    public private(set) var links: [Link] = []
    private let container: CKContainer
    private let file: URL

    public init(container: CKContainer, directory: URL) {
        self.container = container
        file = directory.appending(path: "share-links.plist")
        links = (try? Data(contentsOf: file)).flatMap { try? PropertyListDecoder().decode([Link].self, from: $0) } ?? []
    }

    // 테스트와 스냅숏용.
    public init(preview: [Link]) {
        container = CKContainer(identifier: CloudKitSchema.container)
        file = URL(filePath: "/dev/null")
        links = preview
    }

    public func create(item id: String, title: String, hours: Int, engine: VaultEngine) async throws -> URL {
        let result = try engine.run("item.share-link", input: Input(id: id, hours: hours))
        let output = try JSONDecoder().decode(Output.self, from: result.output)
        guard let sealed = Data(base64Encoded: output.sealed), let url = URL(string: Self.page + "#" + output.fragment) else {
            throw CocoaError(.coderInvalidValue)
        }
        let record = CKRecord(recordType: CloudKitSchema.RecordType.shareLink.rawValue, recordID: CKRecord.ID(recordName: output.record))
        record["sealed"] = sealed
        record["expiresAt"] = Int64(output.expiresMs)
        _ = try await container.publicCloudDatabase.modifyRecords(saving: [record], deleting: [])
        links.append(Link(id: output.record, title: title, expires: Date(timeIntervalSince1970: Double(output.expiresMs) / 1000)))
        save()
        return url
    }

    public func revoke(_ link: Link) async throws {
        _ = try await container.publicCloudDatabase.modifyRecords(saving: [], deleting: [CKRecord.ID(recordName: link.id)])
        links.removeAll { $0.id == link.id }
        save()
    }

    // 서버가 만료를 강제하지 못해서, 만든 기기가 지난 링크의 암호문을 지운다. 웹 페이지도 만료 시각을 보고 거절한다.
    public func sweep(now: Date = .now) async {
        for link in links where link.expires <= now {
            try? await revoke(link)
        }
    }

    private func save() {
        try? FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
        try? PropertyListEncoder().encode(links).write(to: file, options: .atomic)
    }

    private struct Input: Encodable {
        let id: String
        let hours: Int
    }

    private struct Output: Decodable {
        let record: String
        let sealed: String
        let fragment: String
        let expiresMs: UInt64

        enum CodingKeys: String, CodingKey {
            case record, sealed, fragment
            case expiresMs = "expires_ms"
        }
    }
}
#endif
