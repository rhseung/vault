import CoreImage.CIFilterBuiltins
import SwiftUI
import VaultKit
import VaultUI

// Wi-Fi 항목 상세 아래의 접속 묶음. 누르면 이 기기를 그 네트워크에 붙이고, QR은 보기를 누를 때만 그린다.
struct WiFiPanel: View {
    let model: ItemsModel
    let staticRendering: Bool
    @State private var qr: CGImage?
    @State private var joining = false
    @State private var joined = false
    @State private var failure: String?

    var body: some View {
        FieldGroup("접속") {
            FieldRow(failure ?? (joined ? "연결됨" : "네트워크"), highlighted: joined) {
                Text(model.detail?.fields.first { $0.id == "ssid" }?.text ?? "")
            } actions: {
                if joining {
                    ProgressView()
                        .controlSize(.small)
                        .frame(width: Tokens.Size.button, height: Tokens.Size.button)
                } else {
                    Button("연결") {
                        model.withWiFiPassword("Wi-Fi 연결") { approved in Task { await join(approved: approved) } }
                    }
                    .buttonStyle(.capsule(.primary))
                    .padding(.trailing, Tokens.Space.grid)
                }
            }
            FieldRow("QR 코드") {
                if let qr {
                    Image(decorative: qr, scale: 1)
                        .interpolation(.none)
                        .resizable()
                        .frame(width: 160, height: 160)
                        .padding(.vertical, Tokens.Space.grid * 2)
                } else {
                    Text(String(repeating: "•", count: 10))
                }
            } actions: {
                Button {
                    if qr != nil {
                        qr = nil
                    } else {
                        model.withWiFiPassword("QR 보기") { approved in qr = Self.image(model.wifiQR(approved: approved)) }
                    }
                } label: {
                    Image(systemName: qr == nil ? "qrcode" : "eye.slash")
                }
                .buttonStyle(.icon)
                .accessibilityLabel(qr == nil ? "QR 보기" : "QR 가리기")
                .disabled(staticRendering)
            }
        }
        .onChange(of: model.detail?.id) { _, _ in
            qr = nil
            joined = false
            failure = nil
        }
    }

    private func join(approved: Bool) async {
        guard let network = model.wifiNetwork(approved: approved) else { return }
        joining = true
        defer { joining = false }
        do {
            #if os(macOS)
            try WiFi.join(network)
            #else
            try await WiFi.join(network)
            #endif
            joined = true
            failure = nil
        } catch WiFiError.notFound {
            failure = "근처에 없음"
        } catch {
            failure = "연결 못 함"
        }
    }

    static func image(_ payload: String?) -> CGImage? {
        guard let payload else { return nil }
        let filter = CIFilter.qrCodeGenerator()
        filter.message = Data(payload.utf8)
        filter.correctionLevel = "M"
        guard let output = filter.outputImage?.transformed(by: CGAffineTransform(scaleX: 8, y: 8)) else { return nil }
        return CIContext().createCGImage(output, from: output.extent)
    }
}
