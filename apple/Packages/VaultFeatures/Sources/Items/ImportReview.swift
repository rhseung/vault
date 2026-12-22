#if os(macOS)
import AppKit
import Foundation
import Observation
import VaultKit

struct ImportPreview: Decodable, Equatable {
    struct Converted: Decodable, Equatable {
        let from: String
        let to: String
        let count: Int
    }

    struct Duplicate: Decodable, Equatable {
        let title: String
        let existingTitle: String
    }

    struct Unsupported: Decodable, Equatable {
        let title: String
        let reason: String
    }

    let total: Int
    let byType: [String: Int]
    let converted: [Converted]
    let duplicates: [Duplicate]
    let unsupported: [Unsupported]
}

// 다른 앱이 CXP로 넘긴 것이나 내보내기 파일을 적용 전에 보여 주고, 중복을 어떻게 할지 고르게 한다.
@MainActor
@Observable
final class ImportReview: Identifiable {
    enum Phase: Equatable {
        case review
        case done(Int)
    }

    let id = UUID()
    let source: String
    let received: CredentialExchange.Received
    let preview: ImportPreview
    let file: URL?
    var duplicates = CredentialExchange.Duplicates.merge
    var phase = Phase.review
    var fileRemoved = false

    init(source: String, received: CredentialExchange.Received, preview: ImportPreview, file: URL? = nil) {
        self.source = source
        self.received = received
        self.preview = preview
        self.file = file
    }

    var types: [(name: String, count: Int)] {
        preview.byType
            .map { type, count in (name: Self.typeName(type), count: count) }
            .sorted { $0.count > $1.count }
    }

    var skipped: [(title: String, reason: String)] {
        preview.unsupported.map { ($0.title, $0.reason) } + received.skipped.map { ($0.title, $0.reason) }
    }

    static func typeName(_ id: String) -> String {
        VaultEngine.itemTypes.first { $0.id == id }?.name.ko ?? id
    }

    // 평문 내보내기 파일은 가져온 뒤 남겨 둘 이유가 없다.
    func removeFile() {
        guard let file else { return }
        NSWorkspace.shared.recycle([file]) { _, error in
            Task { @MainActor in self.fileRemoved = error == nil }
        }
    }
}

extension ItemsModel {
    public func review(_ received: CredentialExchange.Received, from source: String, file: URL? = nil) {
        perform {
            let result = try engine.run("import.preview", json: received.input)
            let preview = try decoder.decode(ImportPreview.self, from: result.output)
            importReview = ImportReview(source: source, received: received, preview: preview, file: file)
        }
    }

    public func receiveExchange(token: UUID) async {
        do {
            review(try await CredentialExchange.receive(token: token), from: "다른 앱")
        } catch {
            failure = "\(error)"
        }
    }

    func applyImport(_ review: ImportReview) {
        perform {
            let result = try CredentialExchange.apply(review.received, duplicates: review.duplicates, engine: engine)
            record(result.effects)
            review.phase = .done(CredentialExchange.imported(result))
        }
    }
}
#endif
