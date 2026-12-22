#if os(macOS)
import CoreGraphics
import Foundation
import ScreenCaptureKit
import Vision
import VaultCore

// 맥 화면에 떠 있는 2FA QR, 설정 키, 복구 코드를 찾는다.
// 누른 순간에 한 번만 캡처하고 이미지는 메모리에서만 읽은 뒤 버린다.
public struct ScreenFindings: Sendable, Equatable {
    public var otpLinks: [String] = []
    public var setupKeys: [String] = []
    public var recoveryCodes: [String] = []
    public var website: String?

    public init() {}

    public var isEmpty: Bool { otpLinks.isEmpty && setupKeys.isEmpty && recoveryCodes.isEmpty }
}

public enum ScreenScanner {
    public static func scan() async throws -> ScreenFindings {
        let content = try await SCShareableContent.excludingDesktopWindows(false, onScreenWindowsOnly: true)
        let own = content.windows.filter { $0.owningApplication?.processID == ProcessInfo.processInfo.processIdentifier }
        var findings = ScreenFindings()
        for display in content.displays {
            let filter = SCContentFilter(display: display, excludingWindows: own)
            let configuration = SCStreamConfiguration()
            configuration.width = display.width * 2
            configuration.height = display.height * 2
            configuration.showsCursor = false
            let image = try await SCScreenshotManager.captureImage(contentFilter: filter, configuration: configuration)
            findings.merge(try read(image))
        }
        return findings
    }

    public static func read(_ image: CGImage) throws -> ScreenFindings {
        let barcodes = VNDetectBarcodesRequest()
        barcodes.symbologies = [.qr]
        let text = VNRecognizeTextRequest()
        text.recognitionLevel = .accurate
        text.usesLanguageCorrection = false
        try VNImageRequestHandler(cgImage: image).perform([barcodes, text])

        var findings = ScreenFindings()
        for payload in (barcodes.results ?? []).compactMap(\.payloadStringValue)
        where payload.lowercased().hasPrefix("otpauth://totp/") && !findings.otpLinks.contains(payload) {
            findings.otpLinks.append(payload)
        }
        let observations = text.results ?? []
        let lines = observations.compactMap { $0.topCandidates(1).first?.string }
        for observation in observations where observation.boundingBox.minY > addressBarZone {
            if let line = observation.topCandidates(1).first?.string, let site = host(in: line) {
                findings.website = site
                break
            }
        }
        for line in lines {
            if let key = setupKey(in: line), !findings.setupKeys.contains(key) {
                findings.setupKeys.append(key)
            }
        }
        findings.recoveryCodes = parseRecoveryCodes(text: lines.joined(separator: "\n"))
            .filter { code in !findings.setupKeys.contains(code.replacingOccurrences(of: " ", with: "").uppercased()) }
        return findings
    }

    // 브라우저 주소 막대는 화면 맨 위 띠에 있다. 그 띠에서 읽힌 주소만 어느 사이트인지 맞추는 데 쓴다.
    static let addressBarZone = 0.85

    static func host(in line: String) -> String? {
        let trimmed = line.trimmingCharacters(in: .whitespaces).lowercased()
        guard !trimmed.contains(" ") else { return nil }
        let address = trimmed.contains("://") ? trimmed : "https://\(trimmed)"
        guard let host = URL(string: address)?.host(), host.contains("."),
            host.split(separator: ".").last.map({ $0.count >= 2 && $0.allSatisfy(\.isLetter) }) == true
        else { return nil }
        return host
    }

    // 사이트가 QR 옆에 보여 주는 설정 키: Base32 16자 이상, 4자씩 띄어 쓰기도 한다.
    static func setupKey(in line: String) -> String? {
        let compact = line.filter { !$0.isWhitespace }.uppercased()
        let base32 = CharacterSet(charactersIn: "ABCDEFGHIJKLMNOPQRSTUVWXYZ234567=")
        guard compact.count >= 16, compact.count <= 128,
            compact.unicodeScalars.allSatisfy(base32.contains),
            compact.contains(where: \.isLetter)
        else { return nil }
        return compact.trimmingCharacters(in: CharacterSet(charactersIn: "="))
    }
}

extension ScreenFindings {
    mutating func merge(_ other: ScreenFindings) {
        otpLinks += other.otpLinks.filter { !otpLinks.contains($0) }
        setupKeys += other.setupKeys.filter { !setupKeys.contains($0) }
        recoveryCodes += other.recoveryCodes.filter { !recoveryCodes.contains($0) }
        website = website ?? other.website
    }
}

// 찾은 것을 로그인에 붙이고 지금 코드를 복사한다. 코드는 클립보드에 숨김 표시로 90초만 둔다.
public enum TwoFactor {
    public static func link(forSetupKey key: String, issuer: String?, account: String?) throws -> String {
        try otpauthFromSecret(secret: key, issuer: issuer, account: account)
    }

    @MainActor
    public static func copyCurrentCode(engine: VaultEngine, item: String, clipboard: Clipboard = .shared) throws {
        struct Input: Encodable { let id: String }
        struct Output: Decodable { let code: String }
        let result = try engine.run("item.otp-code", input: Input(id: item))
        let output = try JSONDecoder().decode(Output.self, from: result.output)
        clipboard.copy(output.code, concealed: true)
    }
}
#endif
