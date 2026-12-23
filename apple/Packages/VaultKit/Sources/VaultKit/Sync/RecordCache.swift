import CloudKit
import Foundation
import Synchronization
import VaultCore

public typealias SealedItem = VaultCore.SealedItem

// 로컬 사본은 CloudKit에 올리는 것과 같은 암호문이다. 잠긴 동안에도 들고 있다가 풀리면 코어에 넣는다.
public struct RecordCache: Sendable {
    public struct Entry: Codable, Equatable, Sendable {
        public var systemFields: Data?
        public var schema: UInt32
        public var key: Data
        public var content: Data

        public init(systemFields: Data?, schema: UInt32, key: Data, content: Data) {
            self.systemFields = systemFields
            self.schema = schema
            self.key = key
            self.content = content
        }

        public func sealed(id: String) -> SealedItem {
            SealedItem(id: id, schema: schema, key: key, content: content)
        }
    }

    public let directory: URL
    private let changes = ChangeCount()

    // 암호문이 바뀔 때마다 오른다. 데몬에 다시 넘길 때를 안다.
    public var revision: Int { changes.value.withLock { $0 } }

    public init(directory: URL) {
        self.directory = directory
    }

    private var records: URL { directory.appending(path: "records", directoryHint: .isDirectory) }
    private var stateFile: URL { directory.appending(path: "engine-state.plist") }
    private var environmentFile: URL { directory.appending(path: "environment") }

    public func entry(_ id: String) -> Entry? {
        guard let data = try? Data(contentsOf: file(id)) else { return nil }
        return try? PropertyListDecoder().decode(Entry.self, from: data)
    }

    public func ids() -> [String] {
        let names = (try? FileManager.default.contentsOfDirectory(atPath: records.path(percentEncoded: false))) ?? []
        return names.filter { $0.hasSuffix(".plist") }.map { String($0.dropLast(6)) }.sorted()
    }

    public func store(_ entry: Entry, for id: String) throws {
        try FileManager.default.createDirectory(at: records, withIntermediateDirectories: true)
        try write(PropertyListEncoder().encode(entry), to: file(id))
        changes.value.withLock { $0 += 1 }
    }

    public func store(systemFieldsOf record: CKRecord) throws {
        guard var entry = entry(record.recordID.recordName) else { return }
        entry.systemFields = Self.systemFields(of: record)
        try write(PropertyListEncoder().encode(entry), to: file(record.recordID.recordName))
    }

    public func remove(_ id: String) {
        try? FileManager.default.removeItem(at: file(id))
        changes.value.withLock { $0 += 1 }
    }

    public func removeAll() {
        try? FileManager.default.removeItem(at: directory)
        changes.value.withLock { $0 += 1 }
    }

    public func record(for id: CKRecord.ID) -> CKRecord? {
        entry(id.recordName)?.systemFields.flatMap(Self.record(fromSystemFields:))
    }

    public static func record(fromSystemFields data: Data) -> CKRecord? {
        guard let coder = try? NSKeyedUnarchiver(forReadingFrom: data) else { return nil }
        coder.requiresSecureCoding = true
        defer { coder.finishDecoding() }
        return CKRecord(coder: coder)
    }

    public func loadState() -> CKSyncEngine.State.Serialization? {
        guard let data = try? Data(contentsOf: stateFile) else { return nil }
        return try? PropertyListDecoder().decode(CKSyncEngine.State.Serialization.self, from: data)
    }

    public func saveState(_ state: CKSyncEngine.State.Serialization) throws {
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        try write(PropertyListEncoder().encode(state), to: stateFile)
    }

    // 동기화 상태와 변경 태그는 CloudKit 환경마다 다르다. 환경이 바뀌면 암호문만 남기고 버린 뒤, 다시 올려야 하면 true를 돌려준다.
    // 표시가 없는 사본은 환경을 적기 전의 개발 빌드가 만든 것이다.
    public func adopt(environment: String) throws -> Bool {
        let previous = (try? String(contentsOf: environmentFile, encoding: .utf8)) ?? "Development"
        let moved = previous != environment
        if moved {
            for id in ids() {
                guard var entry = entry(id) else { continue }
                entry.systemFields = nil
                try store(entry, for: id)
            }
            if FileManager.default.fileExists(atPath: stateFile.path) {
                try FileManager.default.removeItem(at: stateFile)
            }
        }
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        try write(Data(environment.utf8), to: environmentFile)
        return moved
    }

    public static func systemFields(of record: CKRecord) -> Data {
        let coder = NSKeyedArchiver(requiringSecureCoding: true)
        record.encodeSystemFields(with: coder)
        coder.finishEncoding()
        return coder.encodedData
    }

    private func file(_ id: String) -> URL {
        records.appending(path: "\(id).plist")
    }

    private func write(_ data: Data, to url: URL) throws {
        #if os(macOS)
        try data.write(to: url, options: .atomic)
        #else
        try data.write(to: url, options: [.atomic, .completeFileProtectionUntilFirstUserAuthentication])
        #endif
    }
}

private final class ChangeCount: Sendable {
    let value = Mutex(0)
}
