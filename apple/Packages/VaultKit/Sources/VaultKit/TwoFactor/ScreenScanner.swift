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
    // 코드 바로 위에 "Recovery codes" 같은 제목이 있다. 없으면 다른 글자일 수 있다.
    public var recoveryCodesTitled = false
    public var website: String?

    public init() {}

    public var isEmpty: Bool { otpLinks.isEmpty && setupKeys.isEmpty && recoveryCodes.isEmpty }
}

public struct ScreenShot: @unchecked Sendable {
    let image: CGImage

    public init(_ image: CGImage) {
        self.image = image
    }
}

public enum ScreenScanner {
    public static func capture() async throws -> [ScreenShot] {
        let content = try await SCShareableContent.excludingDesktopWindows(false, onScreenWindowsOnly: true)
        let own = content.windows.filter { $0.owningApplication?.processID == ProcessInfo.processInfo.processIdentifier }
        var shots: [ScreenShot] = []
        for display in content.displays {
            let filter = SCContentFilter(display: display, excludingWindows: own)
            let configuration = SCStreamConfiguration()
            configuration.width = display.width * 2
            configuration.height = display.height * 2
            configuration.showsCursor = false
            shots.append(ScreenShot(try await SCScreenshotManager.captureImage(contentFilter: filter, configuration: configuration)))
        }
        return shots
    }

    // 글자 인식은 처음 쓸 때 모델을 준비하느라 10초 넘게 걸릴 수 있어 QR과 따로 읽는다.
    public static func readCodes(_ shots: [ScreenShot]) throws -> ScreenFindings {
        var findings = ScreenFindings()
        for shot in shots {
            let request = VNDetectBarcodesRequest()
            request.symbologies = [.qr]
            try VNImageRequestHandler(cgImage: shot.image).perform([request])
            for payload in (request.results ?? []).compactMap(\.payloadStringValue)
            where payload.lowercased().hasPrefix("otpauth://totp/") && !findings.otpLinks.contains(payload) {
                findings.otpLinks.append(payload)
            }
        }
        return findings
    }

    public static func readText(_ shots: [ScreenShot]) throws -> ScreenFindings {
        var findings = ScreenFindings()
        for shot in shots {
            findings.merge(try readText(shot))
        }
        return findings
    }

    private static func readText(_ shot: ScreenShot) throws -> ScreenFindings {
        let lines = try recognize(shot)
        var findings = ScreenFindings()
        findings.website = lines.lazy.filter { $0.y + $0.height < 1 - addressBarZone }.compactMap { host(in: $0.text) }.first
        for line in lines {
            if let key = setupKey(in: line.text), !findings.setupKeys.contains(key) {
                findings.setupKeys.append(key)
            }
        }
        var found = findRecoveryCodes(lines: lines, titles: lines)
        if found.wantsTitle {
            found = findRecoveryCodes(lines: lines, titles: try recognize(shot, language: "ko-KR"))
        }
        findings.recoveryCodes = found.codes
            .filter { code in !findings.setupKeys.contains(code.replacingOccurrences(of: " ", with: "").uppercased()) }
        findings.recoveryCodesTitled = found.titled
        return findings
    }

    static func recognize(_ shot: ScreenShot, language: String = "en-US") throws -> [ScreenLine] {
        let request = VNRecognizeTextRequest()
        request.recognitionLevel = .accurate
        request.recognitionLanguages = [language]
        request.usesLanguageCorrection = false
        try VNImageRequestHandler(cgImage: shot.image).perform([request])
        return (request.results ?? []).compactMap { observation in
            guard let text = observation.topCandidates(1).first?.string else { return nil }
            let box = observation.boundingBox
            return ScreenLine(text: foldLookalikes(text: text), x: box.minX, y: 1 - box.maxY, width: box.width, height: box.height)
        }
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
        // "Keep this screen open" 같은 말도 Base32 글자로만 되어 있다.
        // 숫자가 없으면 4자씩 띄어 썼거나 대문자 한 덩어리일 때만 키로 본다.
        let groups = line.split(whereSeparator: \.isWhitespace)
        let isEvenlySpaced = Set(groups.dropLast().map(\.count)) == [4]
        let isOneUppercaseBlock = groups.count == 1 && !line.contains(where: \.isLowercase)
        guard compact.contains(where: \.isNumber) || isEvenlySpaced || isOneUppercaseBlock else { return nil }
        return compact.trimmingCharacters(in: CharacterSet(charactersIn: "="))
    }
}

extension ScreenFindings {
    public mutating func merge(_ other: ScreenFindings) {
        otpLinks += other.otpLinks.filter { !otpLinks.contains($0) }
        setupKeys += other.setupKeys.filter { !setupKeys.contains($0) }
        if other.recoveryCodesTitled, !recoveryCodesTitled {
            recoveryCodes = other.recoveryCodes
            recoveryCodesTitled = true
        } else if other.recoveryCodesTitled == recoveryCodesTitled {
            recoveryCodes += other.recoveryCodes.filter { !recoveryCodes.contains($0) }
        }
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
