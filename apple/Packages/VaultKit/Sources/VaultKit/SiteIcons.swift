#if !os(watchOS)
import CryptoKit
import Foundation
import ImageIO
import Security
import Synchronization
import UniformTypeIdentifiers
import VaultCore

public struct SiteIcon: @unchecked Sendable {
    public let image: CGImage
    // 꽉 찬 정사각형 아이콘(apple-touch-icon 등)은 타일을 채우고, 투명한 작은 파비콘은 바탕 위에 줄여 얹는다.
    public let fullBleed: Bool
}

// 사이트 아이콘은 이 기기가 사이트에서 직접 받는다. 외부 아이콘 서비스에 도메인 목록을 넘기지 않는다(architecture.md).
// 디스크 캐시는 이 기기 키체인의 키로 봉인하고, 파일 이름도 키를 넣은 해시라 캐시만 봐서는 어떤 사이트인지 알 수 없다.
public final class SiteIcons: Sendable {
    public static let shared = SiteIcons()

    static let side = 128
    static let maxBytes = 512 * 1024
    static let refreshAfter: TimeInterval = 30 * 24 * 3600
    static let retryAfter: TimeInterval = 3 * 24 * 3600

    private let directory: URL
    private let session: URLSession
    private let key: SymmetricKey?
    private let memory = Mutex<[String: SiteIcon]>([:])
    private let misses = Mutex<Set<String>>([])

    public init(directory: URL? = nil, key: SymmetricKey? = nil, session: URLSession? = nil) {
        self.directory =
            directory
            ?? URL.cachesDirectory.appendingPathComponent("SiteIcons", isDirectory: true)
        self.key = key ?? SiteIconKey.load()
        self.session = session ?? Self.ephemeralSession()
    }

    // 목록이 깜빡이지 않도록 이미 받은 아이콘은 기다리지 않고 바로 돌려준다.
    public func cached(_ host: String) -> SiteIcon? {
        memory.withLock { $0[host] }
    }

    public func icon(for host: String) async -> SiteIcon? {
        if let hit = cached(host) { return hit }
        if misses.withLock({ $0.contains(host) }) { return nil }
        let stored = readCache(host)
        if let stored, let icon = stored.icon {
            remember(host, icon)
            if Date().timeIntervalSince(stored.at) < Self.refreshAfter { return icon }
        } else if let stored, Date().timeIntervalSince(stored.at) < Self.retryAfter {
            misses.withLock { _ = $0.insert(host) }
            return nil
        }
        let fetched = await fetch(host)
        writeCache(host, icon: fetched)
        if let fetched {
            remember(host, fetched)
            return fetched
        }
        misses.withLock { _ = $0.insert(host) }
        return stored?.icon
    }

    private func remember(_ host: String, _ icon: SiteIcon) {
        memory.withLock { $0[host] = icon }
    }

    // MARK: 받기

    private func fetch(_ host: String) async -> SiteIcon? {
        if host.hasPrefix(Self.appPrefix) {
            return await appStoreIcon(String(host.dropFirst(Self.appPrefix.count)))
        }
        guard let page = URL(string: "https://\(host)/") else { return nil }
        var candidates: [SiteIconCandidate]
        if let fetched = await text(page) {
            let html = fetched.text
            let pageURL = fetched.url.absoluteString
            candidates = siteIconCandidates(html: html, pageUrl: pageURL)
            if let manifest = siteIconManifestUrl(html: html, pageUrl: pageURL).flatMap(URL.init(string:)),
                let json = await text(manifest)?.text
            {
                let favicon = candidates.popLast()
                candidates += siteIconManifestCandidates(json: json, manifestUrl: manifest.absoluteString)
                if let favicon { candidates.append(favicon) }
            }
        } else {
            candidates = siteIconCandidates(html: "", pageUrl: page.absoluteString)
        }
        var fallback: SiteIcon?
        for candidate in candidates.prefix(6) {
            guard let url = URL(string: candidate.url), let data = await bytes(url),
                let decoded = Self.decode(data)
            else { continue }
            if decoded.width >= 32 { return Self.normalize(decoded) }
            if fallback == nil { fallback = Self.normalize(decoded) }
        }
        return fallback
    }

    // 이 기기에 깔리지 않은 앱의 아이콘. 번들 ID만 Apple에 묻고, 그림은 Apple CDN에서 받는다.
    public static let appPrefix = "app:"

    private func appStoreIcon(_ bundle: String) async -> SiteIcon? {
        var components = URLComponents(string: "https://itunes.apple.com/lookup")
        components?.queryItems = [URLQueryItem(name: "bundleId", value: bundle)]
        guard let lookup = components?.url, let json = await download(lookup, accept: "application/json")?.data,
            let result = try? JSONDecoder().decode(AppStoreLookup.self, from: json).results.first,
            let artwork = URL(string: result.artworkUrl512 ?? result.artworkUrl100 ?? ""),
            let data = await bytes(artwork), let decoded = Self.decode(data)
        else { return nil }
        return Self.normalize(decoded)
    }

    private func text(_ url: URL) async -> (text: String, url: URL)? {
        guard let page = await download(url, accept: "text/html,application/manifest+json,application/json") else {
            return nil
        }
        guard let text = String(data: page.data, encoding: .utf8) ?? String(data: page.data, encoding: .isoLatin1) else {
            return nil
        }
        return (text, page.url)
    }

    private func bytes(_ url: URL) async -> Data? {
        await download(url, accept: "image/*")?.data
    }

    private func download(_ url: URL, accept: String) async -> (data: Data, url: URL)? {
        guard url.scheme == "https" else { return nil }
        var request = URLRequest(url: url)
        request.setValue(accept, forHTTPHeaderField: "Accept")
        guard let started = try? await session.bytes(for: request),
            let http = started.1 as? HTTPURLResponse, (200..<300).contains(http.statusCode),
            http.url?.scheme == "https"
        else { return nil }
        if http.expectedContentLength > Self.maxBytes { return nil }
        var data = Data()
        do {
            for try await byte in started.0 {
                data.append(byte)
                if data.count > Self.maxBytes { return nil }
            }
        } catch {
            return nil
        }
        return (data, http.url ?? url)
    }

    private static func ephemeralSession() -> URLSession {
        let configuration = URLSessionConfiguration.ephemeral
        configuration.httpCookieAcceptPolicy = .never
        configuration.httpShouldSetCookies = false
        configuration.urlCache = nil
        configuration.timeoutIntervalForRequest = 8
        configuration.timeoutIntervalForResource = 15
        return URLSession(configuration: configuration)
    }

    // MARK: 그림

    // ICO는 여러 크기를 담으므로 가장 큰 것을 고른다.
    static func decode(_ data: Data) -> CGImage? {
        guard let source = CGImageSourceCreateWithData(data as CFData, nil) else { return nil }
        var best: CGImage?
        for index in 0..<CGImageSourceGetCount(source) {
            guard let image = CGImageSourceCreateImageAtIndex(source, index, nil) else { continue }
            if image.width > best?.width ?? 0 { best = image }
        }
        return best
    }

    static func normalize(_ image: CGImage) -> SiteIcon? {
        let side = min(Self.side, max(image.width, image.height))
        guard let space = CGColorSpace(name: CGColorSpace.sRGB),
            let context = CGContext(
                data: nil,
                width: side,
                height: side,
                bitsPerComponent: 8,
                bytesPerRow: 0,
                space: space,
                bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
            )
        else { return nil }
        context.interpolationQuality = .high
        let scale = Double(side) / Double(max(image.width, image.height))
        let width = Double(image.width) * scale
        let height = Double(image.height) * scale
        context.draw(image, in: CGRect(x: (Double(side) - width) / 2, y: (Double(side) - height) / 2, width: width, height: height))
        guard let drawn = context.makeImage() else { return nil }
        return SiteIcon(image: drawn, fullBleed: side >= 64 && Self.cornersOpaque(context, side: side))
    }

    private static func cornersOpaque(_ context: CGContext, side: Int) -> Bool {
        guard let data = context.data else { return false }
        let row = context.bytesPerRow
        let pixels = data.assumingMemoryBound(to: UInt8.self)
        let inset = max(1, side / 16)
        let points = [(inset, inset), (side - 1 - inset, inset), (inset, side - 1 - inset), (side - 1 - inset, side - 1 - inset)]
        return points.allSatisfy { x, y in pixels[y * row + x * 4 + 3] > 240 }
    }

    static func png(_ image: CGImage) -> Data? {
        let data = NSMutableData()
        guard let destination = CGImageDestinationCreateWithData(data, UTType.png.identifier as CFString, 1, nil) else { return nil }
        CGImageDestinationAddImage(destination, image, nil)
        return CGImageDestinationFinalize(destination) ? data as Data : nil
    }

    // MARK: 봉인한 캐시

    private struct Stored {
        let at: Date
        let icon: SiteIcon?
    }

    private func file(_ host: String) -> URL? {
        guard let key else { return nil }
        let name = HMAC<SHA256>.authenticationCode(for: Data(host.utf8), using: key)
            .map { String(format: "%02x", $0) }
            .joined()
        return directory.appendingPathComponent(name)
    }

    private func readCache(_ host: String) -> Stored? {
        guard let key, let file = file(host), let sealed = try? Data(contentsOf: file),
            let box = try? ChaChaPoly.SealedBox(combined: sealed),
            let plain = try? ChaChaPoly.open(box, using: key, authenticating: Data(host.utf8)),
            plain.count >= 9
        else { return nil }
        let seconds = plain.prefix(8).withUnsafeBytes { $0.loadUnaligned(as: UInt64.self) }
        let at = Date(timeIntervalSince1970: TimeInterval(UInt64(littleEndian: seconds)))
        let fullBleed = plain[plain.startIndex + 8] == 1
        let png = plain.dropFirst(9)
        guard !png.isEmpty else { return Stored(at: at, icon: nil) }
        guard let image = Self.decode(Data(png)) else { return nil }
        return Stored(at: at, icon: SiteIcon(image: image, fullBleed: fullBleed))
    }

    private func writeCache(_ host: String, icon: SiteIcon?) {
        guard let key, let file = file(host) else { return }
        var plain = withUnsafeBytes(of: UInt64(Date().timeIntervalSince1970).littleEndian) { Data($0) }
        plain.append(icon?.fullBleed == true ? 1 : 0)
        if let icon {
            guard let png = Self.png(icon.image) else { return }
            plain.append(png)
        }
        guard let sealed = try? ChaChaPoly.seal(plain, using: key, authenticating: Data(host.utf8)).combined else { return }
        try? FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        try? sealed.write(to: file, options: .atomic)
    }
}

// 아이콘 캐시 키는 이 기기에만 둔다. 동기화하지 않으므로 기기마다 아이콘을 따로 받는다.
enum SiteIconKey {
    static let service = "me.rhseung.vault.site-icons"

    static func load() -> SymmetricKey? {
        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: "cache",
            kSecUseDataProtectionKeychain as String: kCFBooleanTrue as Any,
        ]
        var request = query
        request[kSecReturnData as String] = kCFBooleanTrue
        request[kSecMatchLimit as String] = kSecMatchLimitOne
        var result: CFTypeRef?
        if SecItemCopyMatching(request as CFDictionary, &result) == errSecSuccess, let data = result as? Data, data.count == 32 {
            return SymmetricKey(data: data)
        }
        let key = SymmetricKey(size: .bits256)
        var attributes = query
        attributes[kSecValueData as String] = key.withUnsafeBytes { Data($0) }
        attributes[kSecAttrAccessible as String] = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
        SecItemDelete(query as CFDictionary)
        return SecItemAdd(attributes as CFDictionary, nil) == errSecSuccess ? key : nil
    }
}

private struct AppStoreLookup: Decodable {
    struct Result: Decodable {
        let artworkUrl100: String?
        let artworkUrl512: String?
    }

    let results: [Result]
}
#endif
