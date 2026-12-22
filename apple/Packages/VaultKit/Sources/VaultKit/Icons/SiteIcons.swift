import CryptoKit
import Foundation
#if canImport(AppKit)
import AppKit
#elseif canImport(UIKit)
import UIKit
#endif

// 웹사이트 아이콘은 기기가 사이트에서 직접 받는다. 외부 아이콘 서비스에 물으면 금고에 든 도메인 목록이 그 서비스에 남는다.
// 받은 그림은 이 기기에만 두는 키로 암호화해 캐시한다. 파일 이름도 호스트의 해시라 캐시 폴더만 봐서는 어떤 사이트인지 모른다.
public actor SiteIcons {
    public static let shared = SiteIcons(
        directory: FileManager.default.urls(for: .cachesDirectory, in: .userDomainMask)[0]
            .appendingPathComponent("SiteIcons", isDirectory: true)
    )

    static let fresh: TimeInterval = 30 * 24 * 60 * 60
    // 아이콘이 없던 사이트는 금방 다시 본다. 사이트가 아이콘을 새로 달았거나 그때 네트워크가 끊겼을 수 있다.
    static let missingFresh: TimeInterval = 3 * 24 * 60 * 60
    static let maxBytes = 1_000_000

    private let directory: URL
    private let fetcher: @Sendable (URL) async -> (Data, URL)?
    private var memory: [String: Data?] = [:]
    private var running: [String: Task<Data?, Never>] = [:]
    private var key: SymmetricKey?

    public init(directory: URL, fetcher: (@Sendable (URL) async -> (Data, URL)?)? = nil) {
        self.directory = directory
        self.fetcher = fetcher ?? Self.download
    }

    public func icon(host: String) async -> Data? {
        let host = host.lowercased()
        guard Self.valid(host) else { return nil }
        if let cached = memory[host] { return cached }
        if let stored = load(host), Date().timeIntervalSince(stored.date) < (stored.data == nil ? Self.missingFresh : Self.fresh) {
            memory[host] = stored.data
            return stored.data
        }
        if let task = running[host] { return await task.value }
        let fetcher = fetcher
        let task = Task { await Self.find(host: host, fetcher: fetcher) }
        running[host] = task
        let data = await task.value
        running[host] = nil
        memory[host] = data
        save(host, data: data)
        return data
    }

    static func valid(_ host: String) -> Bool {
        host.contains(".") && !host.contains("/") && !host.contains(" ") && URL(string: "https://\(host)/") != nil
    }

    static func find(host: String, fetcher: @Sendable (URL) async -> (Data, URL)?) async -> Data? {
        guard let root = URL(string: "https://\(host)/") else { return nil }
        var candidates: [URL] = []
        if let (html, base) = await fetcher(root) {
            let page = String(decoding: html.prefix(512_000), as: UTF8.self)
            let links = IconLinks.parse(page, base: base)
            candidates += links.icons
            if let manifest = links.manifest, let (json, url) = await fetcher(manifest) {
                candidates += IconLinks.manifestIcons(json, base: url)
            }
        }
        candidates += ["apple-touch-icon.png", "favicon.ico"].compactMap { URL(string: $0, relativeTo: root)?.absoluteURL }
        // 큰 그림이 나오면 바로 쓰고, 끝까지 작은 것만 나오면 그중 가장 큰 것을 쓴다. 목록 칸은 레티나에서 52px이다.
        var best: (side: Double, data: Data)?
        var seen = Set<URL>()
        for url in candidates where seen.insert(url).inserted {
            guard let (data, _) = await fetcher(url), data.count <= maxBytes, let side = side(data) else { continue }
            if side >= 64 { return data }
            if side > (best?.side ?? 0) { best = (side, data) }
        }
        return best?.data
    }

    static func side(_ data: Data) -> Double? {
        #if canImport(AppKit)
        guard let image = NSImage(data: data) else { return nil }
        let pixels = image.representations.map { Double(min($0.pixelsWide, $0.pixelsHigh)) }.max() ?? 0
        let side = max(pixels, Double(min(image.size.width, image.size.height)))
        #elseif canImport(UIKit)
        guard let image = UIImage(data: data) else { return nil }
        let side = Double(min(image.size.width, image.size.height) * image.scale)
        #endif
        return side >= 16 ? side : nil
    }

    @Sendable static func download(_ url: URL) async -> (Data, URL)? {
        guard url.scheme == "https" else { return nil }
        guard let (data, response) = try? await session.data(from: url),
            let http = response as? HTTPURLResponse, http.statusCode == 200, response.url?.scheme == "https"
        else { return nil }
        return (data, response.url ?? url)
    }

    // 쿠키와 캐시를 남기지 않는다. 아이콘을 받으러 간 기록이 다른 앱의 웹 세션과 섞이지 않게 한다.
    static let session: URLSession = {
        let configuration = URLSessionConfiguration.ephemeral
        configuration.timeoutIntervalForRequest = 10
        configuration.httpCookieAcceptPolicy = .never
        configuration.httpAdditionalHeaders = ["Accept": "text/html,image/*;q=0.9,*/*;q=0.5"]
        return URLSession(configuration: configuration)
    }()

    private func file(_ host: String) -> URL {
        let digest = SHA256.hash(data: Data(host.utf8)).map { String(format: "%02x", $0) }.joined()
        return directory.appendingPathComponent(digest)
    }

    private func load(_ host: String) -> (date: Date, data: Data?)? {
        guard let key = cacheKey(), let sealed = try? Data(contentsOf: file(host)),
            let box = try? AES.GCM.SealedBox(combined: sealed),
            let plain = try? AES.GCM.open(box, using: key, authenticating: Data(host.utf8)),
            plain.count >= 8
        else { return nil }
        let seconds = plain.prefix(8).withUnsafeBytes { $0.loadUnaligned(as: UInt64.self) }
        let image = plain.dropFirst(8)
        return (Date(timeIntervalSince1970: TimeInterval(UInt64(littleEndian: seconds))), image.isEmpty ? nil : Data(image))
    }

    private func save(_ host: String, data: Data?) {
        guard let key = cacheKey() else { return }
        var plain = withUnsafeBytes(of: UInt64(Date().timeIntervalSince1970).littleEndian) { Data($0) }
        plain += data ?? Data()
        guard let sealed = try? AES.GCM.seal(plain, using: key, authenticating: Data(host.utf8)).combined else { return }
        try? FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        try? sealed.write(to: file(host), options: [.atomic, .completeFileProtection])
    }

    private func cacheKey() -> SymmetricKey? {
        if let key { return key }
        key = try? IconCacheKey.loadOrCreate()
        return key
    }
}

// 아이콘 캐시를 감싸는 키. 금고 키와 따로 두어, 잠긴 동안에도 목록 아이콘을 그릴 수 있게 한다.
enum IconCacheKey {
    static let service = "me.rhseung.vault.icons"

    static var query: [String: Any] {
        [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: "key",
            kSecUseDataProtectionKeychain as String: kCFBooleanTrue as Any,
        ]
    }

    static func loadOrCreate() throws -> SymmetricKey {
        var lookup = query
        lookup[kSecReturnData as String] = kCFBooleanTrue
        var result: CFTypeRef?
        if SecItemCopyMatching(lookup as CFDictionary, &result) == errSecSuccess, let data = result as? Data {
            return SymmetricKey(data: data)
        }
        let key = SymmetricKey(size: .bits256)
        var attributes = query
        attributes[kSecValueData as String] = key.withUnsafeBytes { Data($0) }
        attributes[kSecAttrAccessible as String] = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
        let status = SecItemAdd(attributes as CFDictionary, nil)
        guard status == errSecSuccess else { throw KeychainError.crypto }
        return key
    }
}
