#if os(iOS)
import SwiftUI
import VaultUI
import VisionKit

// 항목 목록의 카메라 버튼. QR은 읽자마자 저장하고, 카드와 신분증은 찍은 뒤 확인 화면을 거친다.
struct PhoneScanSheet: View {
    let model: ItemsModel
    @Environment(\.dismiss) private var dismiss
    @State private var kind: ScanKind = .code
    @State private var draft: ScanDraft?
    @State private var unreadable = false

    var body: some View {
        NavigationStack {
            Group {
                if let draft {
                    ScrollView {
                        ScanReviewView(
                            draft: draft,
                            save: { draft in
                                model.saveScanDraft(draft)
                                dismiss()
                            },
                            retake: { self.draft = nil }
                        )
                    }
                } else {
                    PhoneScanner(text: kind != .code) { result in
                        switch result {
                        case .code(let payload):
                            if case .saved = model.saveScannedCode(payload) {
                                dismiss()
                            } else {
                                unreadable = true
                            }
                        case .lines(let lines):
                            draft = model.readScannedText(lines, kind: kind)
                        }
                    }
                    .id(kind)
                    .ignoresSafeArea(edges: .bottom)
                }
            }
            .background(.token(Tokens.Colors.background))
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .principal) {
                    Picker("종류", selection: $kind) {
                        ForEach(ScanKind.allCases) { Text($0.title).tag($0) }
                    }
                    .pickerStyle(.segmented)
                    .disabled(draft != nil)
                }
                ToolbarItem(placement: .cancellationAction) {
                    Button("닫기") { dismiss() }
                }
            }
            .alert("2단계 인증이나 Wi-Fi QR이 아님", isPresented: $unreadable) {
                Button("확인", role: .cancel) {}
            }
        }
    }
}

// 2FA 화면의 복구 코드를 찍어 그 로그인 항목에 넣는다.
struct PhoneRecoveryScanSheet: View {
    let model: ItemsModel
    let id: String
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            PhoneScanner(text: true) { result in
                if case .lines(let lines) = result {
                    model.saveRecoveryCodes(lines, into: id)
                    dismiss()
                }
            }
            .ignoresSafeArea(edges: .bottom)
            .navigationTitle("복구 코드")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("닫기") { dismiss() }
                }
            }
        }
    }
}

enum ScanResult {
    case code(String)
    case lines([String])
}

struct PhoneScanner: View {
    let text: Bool
    let found: (ScanResult) -> Void
    @State private var handle = ScannerHandle()

    var body: some View {
        if DataScannerViewController.isSupported, DataScannerViewController.isAvailable {
            ZStack(alignment: .bottom) {
                ScannerView(text: text, found: found, handle: handle)
                if text {
                    Button {
                        let lines = handle.lines()
                        if !lines.isEmpty { found(.lines(lines)) }
                    } label: {
                        Circle()
                            .strokeBorder(.white, lineWidth: 4)
                            .background(Circle().fill(.white.opacity(0.85)).padding(6))
                            .frame(width: 72, height: 72)
                    }
                    .accessibilityLabel("찍기")
                    .padding(.bottom, 40)
                }
            }
        } else {
            Text("이 기기에서는 카메라를 쓸 수 없음")
                .tokenFont(Tokens.Fonts.bodyStrong)
                .foregroundStyle(.token(Tokens.Colors.textSecondary))
                .frame(maxWidth: .infinity, maxHeight: .infinity)
        }
    }
}

@MainActor
final class ScannerHandle {
    weak var coordinator: ScannerView.Coordinator?

    func lines() -> [String] {
        coordinator?.lines() ?? []
    }
}

struct ScannerView: UIViewControllerRepresentable {
    let text: Bool
    let found: (ScanResult) -> Void
    let handle: ScannerHandle

    func makeUIViewController(context: Context) -> DataScannerViewController {
        let types: Set<DataScannerViewController.RecognizedDataType> =
            text ? [.text(languages: ["ko-KR", "en-US"])] : [.barcode(symbologies: [.qr])]
        let scanner = DataScannerViewController(
            recognizedDataTypes: types,
            qualityLevel: .accurate,
            recognizesMultipleItems: text,
            isHighFrameRateTrackingEnabled: false,
            isHighlightingEnabled: true
        )
        scanner.delegate = context.coordinator
        try? scanner.startScanning()
        handle.coordinator = context.coordinator
        return scanner
    }

    func updateUIViewController(_ scanner: DataScannerViewController, context: Context) {}

    static func dismantleUIViewController(_ scanner: DataScannerViewController, coordinator: Coordinator) {
        scanner.stopScanning()
    }

    func makeCoordinator() -> Coordinator {
        Coordinator(found: found)
    }

    @MainActor
    final class Coordinator: NSObject, DataScannerViewControllerDelegate {
        private let found: (ScanResult) -> Void
        private var items: [RecognizedItem] = []
        private var reported = false

        init(found: @escaping (ScanResult) -> Void) {
            self.found = found
        }

        func dataScanner(_ scanner: DataScannerViewController, didAdd added: [RecognizedItem], allItems: [RecognizedItem]) {
            items = allItems
            for item in added {
                if case .barcode(let barcode) = item, let payload = barcode.payloadStringValue, !reported {
                    reported = true
                    found(.code(payload))
                }
            }
        }

        func dataScanner(_ scanner: DataScannerViewController, didUpdate updated: [RecognizedItem], allItems: [RecognizedItem]) {
            items = allItems
        }

        func dataScanner(_ scanner: DataScannerViewController, didRemove removed: [RecognizedItem], allItems: [RecognizedItem]) {
            items = allItems
        }

        // 화면 위에서 아래 순서로 줄을 모은다. 한 덩어리에 여러 줄이 있으면 나눈다.
        func lines() -> [String] {
            items
                .compactMap { item -> (CGFloat, String)? in
                    guard case .text(let text) = item else { return nil }
                    return (text.bounds.topLeft.y, text.transcript)
                }
                .sorted { $0.0 < $1.0 }
                .flatMap { $0.1.split(separator: "\n").map(String.init) }
        }
    }
}
#endif
