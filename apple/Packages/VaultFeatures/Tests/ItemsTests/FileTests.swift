import Foundation
import SwiftUI
import Testing
import VaultKit
import VaultUI

@testable import Items

private struct CreateNote: Encodable {
    let type = "secure-note"
    let title: String
}

@MainActor
private func modelWithNote() throws -> ItemsModel {
    let engine = VaultEngine(device: "test")
    _ = try engine.run("item.create", input: CreateNote(title: "가족 서류"))
    let model = ItemsModel(engine: engine)
    model.reload()
    return model
}

private func temporaryFile(_ name: String, _ data: Data) throws -> URL {
    let folder = FileManager.default.temporaryDirectory.appending(path: UUID().uuidString, directoryHint: .isDirectory)
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    let url = folder.appending(path: name)
    try data.write(to: url)
    return url
}

@MainActor
@Test func keepsSmallFilesInTheFieldWithoutSync() async throws {
    let model = try modelWithNote()
    let url = try temporaryFile("lease.txt", Data("fake lease".utf8))
    await model.attach([url])
    let field = try #require(model.detail?.fields.first { $0.kind == "file" })
    #expect(field.label == "lease.txt")
    #expect(field.file?.size == 10)
    #expect(try await model.fileData(field) == Data("fake lease".utf8))
    model.removeFile(field)
    #expect(model.detail?.fields.contains { $0.kind == "file" } != true)
}

@MainActor
@Test func refusesLargeFilesWithoutSync() async throws {
    let model = try modelWithNote()
    let url = try temporaryFile("big.bin", Data(count: ItemsModel.inlineFileLimit + 1))
    await model.attach([url])
    #expect(model.detail?.fields.contains { $0.kind == "file" } != true)
    #expect(model.failure != nil)
}

@Test func readsImportedFileValues() throws {
    let json = #"{"name":"scan.pdf","size":2048,"data":"AA=="}"#
    let file = try JSONDecoder().decode(FileValue.self, from: Data(json.utf8))
    #expect(file.isPDF)
    #expect(!file.isImage)
    #expect(file.attachment == nil)
}

#if os(macOS)
@MainActor
@Test func writesFileSnapshot() async throws {
    guard let directory = ProcessInfo.processInfo.environment["VAULTUI_SNAPSHOTS"] else { return }
    let folder = URL(fileURLWithPath: directory, isDirectory: true)
    let model = try modelWithNote()
    await model.attach([
        try temporaryFile("여권 사본.png", try samplePNG()),
        try temporaryFile("가족관계증명서.pdf", samplePDF()),
    ])
    let detail = try #require(model.detail)
    try writeView("mac-files", to: folder) {
        ItemDetailView(model: model, detail: detail, staticRendering: true)
            .padding(Tokens.Space.sectionGap)
            .frame(width: 440)
            .background(.token(Tokens.Colors.background))
    }
}

private func samplePNG() throws -> Data {
    let image = NSImage(size: NSSize(width: 120, height: 84), flipped: false) { rect in
        NSColor(red: 0.12, green: 0.48, blue: 0.39, alpha: 1).setFill()
        rect.fill()
        NSColor.white.withAlphaComponent(0.85).setFill()
        NSRect(x: 12, y: 40, width: 60, height: 8).fill()
        NSRect(x: 12, y: 26, width: 90, height: 8).fill()
        return true
    }
    let tiff = try #require(image.tiffRepresentation)
    return try #require(NSBitmapImageRep(data: tiff)?.representation(using: .png, properties: [:]))
}

private func samplePDF() -> Data {
    let data = NSMutableData()
    var box = CGRect(x: 0, y: 0, width: 595, height: 842)
    guard let consumer = CGDataConsumer(data: data), let context = CGContext(consumer: consumer, mediaBox: &box, nil) else {
        return Data()
    }
    context.beginPDFPage(nil)
    context.setFillColor(CGColor(gray: 0.85, alpha: 1))
    for row in 0..<12 {
        context.fill(CGRect(x: 60, y: 720 - row * 40, width: 400 - (row % 3) * 80, height: 14))
    }
    context.endPDFPage()
    context.closePDF()
    return data as Data
}
#endif
