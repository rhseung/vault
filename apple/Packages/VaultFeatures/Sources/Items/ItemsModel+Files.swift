import Foundation
import UniformTypeIdentifiers
import VaultKit

// 파일 칸의 값. 새 파일은 Attachment 레코드를 가리키고, 가져오기로 들어온 작은 파일은 data에 바로 들어 있다.
struct FileValue: Codable, Equatable, Sendable {
    var name: String
    var size: Int?
    var type: String?
    var attachment: String?
    var data: String?

    var isImage: Bool { type?.hasPrefix("image/") ?? Self.imageExtensions.contains(fileExtension) }
    var isPDF: Bool { type == "application/pdf" || fileExtension == "pdf" }

    var sizeText: String {
        size.map { ByteCountFormatter.string(fromByteCount: Int64($0), countStyle: .file) } ?? ""
    }

    private var fileExtension: String { (name as NSString).pathExtension.lowercased() }
    private static let imageExtensions: Set = ["png", "jpg", "jpeg", "heic", "gif", "webp", "tiff"]
}

extension ItemDetail.Field {
    var file: FileValue? {
        guard kind == "file", let value else { return nil }
        return try? JSONDecoder().decode(FileValue.self, from: Data(value.utf8))
    }
}

extension ItemsModel {
    // 첨부를 받는 곳이 없으면(테스트, 동기화 전) 가져오기와 같은 크기까지만 칸 안에 넣는다.
    static let inlineFileLimit = 512 * 1024

    func attach(_ urls: [URL]) async {
        guard let item = selection else { return }
        var problem: String?
        for url in urls {
            do {
                try await attach(url, to: item)
            } catch AttachmentError.tooLarge {
                problem = "\(url.lastPathComponent) 파일이 너무 큼"
            } catch {
                problem = "\(url.lastPathComponent) 첨부하지 못함"
            }
        }
        reload()
        failure = problem
    }

    private func attach(_ url: URL, to item: String) async throws {
        let scoped = url.startAccessingSecurityScopedResource()
        defer { if scoped { url.stopAccessingSecurityScopedResource() } }
        let data = try Data(contentsOf: url)
        let type = (try? url.resourceValues(forKeys: [.contentTypeKey]))?.contentType?.preferredMIMEType
        var value = FileValue(name: url.lastPathComponent, size: data.count, type: type)
        if let files {
            let id = UUID().uuidString.replacingOccurrences(of: "-", with: "").lowercased()
            try await files.attach(data, id: id, to: item)
            value.attachment = id
        } else if data.count <= Self.inlineFileLimit {
            value.data = data.base64EncodedString()
        } else {
            throw AttachmentError.tooLarge
        }
        let json = String(bytes: try JSONEncoder().encode(value), encoding: .utf8) ?? ""
        let input = AddFileField(item: item, label: value.name, value: json)
        record(try engine.run("item.add-field", input: input).effects)
    }

    func fileData(_ field: ItemDetail.Field) async throws -> Data {
        guard let file = field.file, let item = detail?.id else { throw AttachmentError.missing }
        if let inline = file.data, let data = Data(base64Encoded: inline) { return data }
        guard let id = file.attachment, let files else { throw AttachmentError.missing }
        return try await files.open(id, of: item)
    }

    func removeFile(_ field: ItemDetail.Field) {
        guard let item = detail?.id else { return }
        let attachment = field.file?.attachment
        perform {
            record(try engine.run("item.remove-field", input: RemoveFileField(item: item, field: field.id)).effects)
        }
        if let attachment, let files {
            Task { await files.detach(attachment) }
        }
    }

    // 편집기에서 지운 파일 칸도 레코드를 같이 지운다.
    func detachRemovedFiles(_ removed: [String], from detail: ItemDetail) {
        guard let files else { return }
        let ids = detail.fields.filter { removed.contains($0.id) }.compactMap { $0.file?.attachment }
        Task {
            for id in ids { await files.detach(id) }
        }
    }

    // 열어 볼 때만 평문을 임시 폴더에 쓴다. 잠그면 폴더째 지운다.
    static var openedFiles: URL {
        FileManager.default.temporaryDirectory.appending(path: "vault-opened", directoryHint: .isDirectory)
    }

    func temporaryCopy(_ field: ItemDetail.Field) async throws -> URL {
        let data = try await fileData(field)
        let folder = Self.openedFiles.appending(path: UUID().uuidString, directoryHint: .isDirectory)
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        let url = folder.appending(path: field.file?.name ?? field.label)
        try data.write(to: url, options: [.atomic, .completeFileProtection])
        return url
    }

    static func removeOpenedFiles() {
        try? FileManager.default.removeItem(at: openedFiles)
    }
}

private struct AddFileField: Encodable {
    let item: String
    let kind = "file"
    let label: String
    let value: String
}

private struct RemoveFileField: Encodable {
    let item: String
    let field: String
}
