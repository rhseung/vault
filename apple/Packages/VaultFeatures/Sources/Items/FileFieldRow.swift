import PDFKit
import SwiftUI
import VaultKit
import VaultUI
import Vision

#if os(macOS)
typealias PlatformImage = NSImage
#else
typealias PlatformImage = UIImage
#endif

// 파일 칸. 누르면 기본 앱으로 열고, 이미지와 PDF는 오른쪽에 작은 미리보기를 둔다.
struct FileFieldRow: View {
    let model: ItemsModel
    let field: ItemDetail.Field
    var staticRendering = false
    @State private var thumbnail: PlatformImage?

    // 칸 안에 든 작은 파일은 바로 그린다. 스냅숏은 비동기 작업을 기다리지 않는다.
    init(model: ItemsModel, field: ItemDetail.Field, staticRendering: Bool = false) {
        self.model = model
        self.field = field
        self.staticRendering = staticRendering
        if let file = field.file, file.isImage || file.isPDF, let inline = file.data, let data = Data(base64Encoded: inline) {
            _thumbnail = State(initialValue: FileThumbnail.make(data, pdf: file.isPDF))
        }
    }

    var body: some View {
        let file = field.file
        FieldRow(field.label) {
            Text(file?.sizeText ?? "")
                .monospacedDigit()
                .foregroundStyle(.token(Tokens.Colors.textSecondary))
        } actions: {
            if let thumbnail {
                Self.image(thumbnail)
                    .scaledToFill()
                    .frame(width: Tokens.Size.listIcon, height: Tokens.Size.listIcon)
                    .background(.token(Tokens.Colors.fill), in: .rect(cornerRadius: Tokens.Radius.listIcon))
                    .clipShape(.rect(cornerRadius: Tokens.Radius.listIcon))
                    .accessibilityHidden(true)
            }
            if !staticRendering {
                FileActionsMenu(model: model, field: field)
            }
        }
        .contentShape(Rectangle())
        .onTapGesture { Task { await model.openFile(field) } }
        .accessibilityAddTraits(.isButton)
        .accessibilityAction(named: "열기") { Task { await model.openFile(field) } }
        .task(id: field.value) {
            guard !staticRendering, thumbnail == nil, let file, file.isImage || file.isPDF else { return }
            thumbnail = (try? await model.fileData(field)).flatMap { FileThumbnail.make($0, pdf: file.isPDF) }
        }
    }

    private static func image(_ image: PlatformImage) -> some View {
        #if os(macOS)
        Image(nsImage: image).resizable().accessibilityHidden(true)
        #else
        Image(uiImage: image).resizable().accessibilityHidden(true)
        #endif
    }
}

struct FileActionsMenu: View {
    let model: ItemsModel
    let field: ItemDetail.Field

    var body: some View {
        Menu {
            Button("열기") { Task { await model.openFile(field) } }
            #if os(macOS)
            Button("다른 이름으로 저장…") { Task { await model.saveFile(field) } }
            #endif
            if let file = field.file, file.isImage || file.isPDF {
                Button("글자 복사") { Task { await model.copyText(in: field) } }
            }
            Divider()
            Button("삭제", role: .destructive) { model.removeFile(field) }
        } label: {
            Image(systemName: "ellipsis")
                .accessibilityLabel("파일 동작")
        }
        .menuStyle(.button)
        .menuIndicator(.hidden)
        .buttonStyle(.icon)
        .fixedSize()
    }
}

enum FileThumbnail {
    static func make(_ data: Data, pdf: Bool) -> PlatformImage? {
        if pdf {
            let side = Tokens.Size.listIcon * 3
            return PDFDocument(data: data)?.page(at: 0)?.thumbnail(of: CGSize(width: side, height: side), for: .cropBox)
        }
        return PlatformImage(data: data)
    }

    // 문자 인식은 기기 안에서만 한다. PDF는 앞쪽 몇 장을 그려서 읽는다.
    static func pages(_ data: Data, pdf: Bool) -> [CGImage] {
        guard pdf else { return cgImage(PlatformImage(data: data)).map { [$0] } ?? [] }
        guard let document = PDFDocument(data: data) else { return [] }
        return (0..<min(document.pageCount, 10)).compactMap { index in
            let page = document.page(at: index)
            return cgImage(page?.thumbnail(of: CGSize(width: 2000, height: 2000), for: .cropBox))
        }
    }

    static func recognize(_ images: [CGImage]) throws -> String {
        var lines: [String] = []
        for image in images {
            let request = VNRecognizeTextRequest()
            request.recognitionLevel = .accurate
            request.recognitionLanguages = ["ko-KR", "en-US"]
            try VNImageRequestHandler(cgImage: image).perform([request])
            lines += (request.results ?? []).compactMap { $0.topCandidates(1).first?.string }
        }
        return lines.joined(separator: "\n")
    }

    private static func cgImage(_ image: PlatformImage?) -> CGImage? {
        #if os(macOS)
        image?.cgImage(forProposedRect: nil, context: nil, hints: nil)
        #else
        image?.cgImage
        #endif
    }
}

extension ItemsModel {
    func openFile(_ field: ItemDetail.Field) async {
        do {
            let url = try await temporaryCopy(field)
            #if os(macOS)
            NSWorkspace.shared.open(url)
            #else
            _ = await UIApplication.shared.open(url)
            #endif
        } catch {
            failure = "\(field.label) 열지 못함"
        }
    }

    func copyText(in field: ItemDetail.Field) async {
        guard let file = field.file, let data = try? await fileData(field) else { return }
        let text = (try? FileThumbnail.recognize(FileThumbnail.pages(data, pdf: file.isPDF))) ?? ""
        if text.isEmpty {
            failure = "\(field.label)에서 글자를 찾지 못함"
        } else {
            copyRaw(text)
        }
    }

    #if os(macOS)
    func saveFile(_ field: ItemDetail.Field) async {
        let panel = NSSavePanel()
        panel.nameFieldStringValue = field.file?.name ?? field.label
        guard panel.runModal() == .OK, let url = panel.url else { return }
        do {
            try await fileData(field).write(to: url, options: .atomic)
        } catch {
            failure = "\(field.label) 저장하지 못함"
        }
    }

    func chooseFiles() async {
        let panel = NSOpenPanel()
        panel.allowsMultipleSelection = true
        panel.canChooseDirectories = false
        guard panel.runModal() == .OK else { return }
        await attach(panel.urls)
    }
    #endif
}

// ImageRenderer는 끌어놓기 영역을 그리지 못하고 노란 자리표시로 덮으므로, 스냅숏에서는 붙이지 않는다.
extension View {
    @ViewBuilder
    func fileDrop(enabled: Bool, perform: @escaping ([URL]) -> Void) -> some View {
        if enabled {
            dropDestination(for: URL.self) { urls, _ in
                perform(urls)
                return true
            }
        } else {
            self
        }
    }
}
