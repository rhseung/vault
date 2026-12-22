import Foundation

// 페이지 머리의 <link>에서 아이콘 후보를 고른다. 목록 칸이 작아도 레티나에서 뭉개지지 않게 큰 것부터 둔다.
// SVG와 mask-icon은 뺀다. mask-icon은 한 색 실루엣이고, SVG는 플랫폼마다 그리는 결과가 달라서다.
public enum IconLinks {
    public struct Result: Equatable {
        public var icons: [URL]
        public var manifest: URL?
    }

    public static func parse(_ html: String, base: URL) -> Result {
        let base = baseHref(html, page: base)
        var ranked: [(score: Int, url: URL)] = []
        var manifest: URL?
        for tag in tags(html, name: "link") {
            let attributes = attributes(tag)
            guard let href = attributes["href"], !href.isEmpty, let url = URL(string: href, relativeTo: base)?.absoluteURL else {
                continue
            }
            let rel = Set((attributes["rel"] ?? "").lowercased().split(separator: " ").map(String.init))
            if rel.contains("manifest") {
                manifest = manifest ?? url
                continue
            }
            let touch = rel.contains("apple-touch-icon") || rel.contains("apple-touch-icon-precomposed")
            guard !rel.contains("mask-icon"), rel.contains("icon") || touch, !svg(url: url, type: attributes["type"]) else { continue }
            ranked.append(((touch ? 1000 : 0) + largest(attributes["sizes"]), url))
        }
        let icons = ranked.enumerated().sorted { ($0.element.score, -$0.offset) > ($1.element.score, -$1.offset) }.map(\.element.url)
        return Result(icons: icons, manifest: manifest)
    }

    public static func manifestIcons(_ json: Data, base: URL) -> [URL] {
        struct Manifest: Decodable {
            struct Icon: Decodable {
                let src: String
                let sizes: String?
                let type: String?
                let purpose: String?
            }
            let icons: [Icon]?
        }
        guard let manifest = try? JSONDecoder().decode(Manifest.self, from: json) else { return [] }
        return (manifest.icons ?? [])
            .filter { !($0.purpose ?? "").contains("monochrome") }
            .compactMap { icon -> (Int, URL)? in
                guard let url = URL(string: icon.src, relativeTo: base)?.absoluteURL, !svg(url: url, type: icon.type) else { return nil }
                return (largest(icon.sizes), url)
            }
            .sorted { $0.0 > $1.0 }
            .map(\.1)
    }

    static func svg(url: URL, type: String?) -> Bool {
        type?.lowercased().contains("svg") == true || url.pathExtension.lowercased() == "svg"
    }

    static func largest(_ sizes: String?) -> Int {
        (sizes ?? "").lowercased().split(separator: " ")
            .compactMap { $0.split(separator: "x").first.flatMap { Int($0) } }
            .max() ?? 16
    }

    static func baseHref(_ html: String, page: URL) -> URL {
        tags(html, name: "base").lazy
            .compactMap { attributes($0)["href"] }
            .compactMap { URL(string: $0, relativeTo: page)?.absoluteURL }
            .first ?? page
    }

    static func tags(_ html: String, name: String) -> [Substring] {
        let pattern = "<\(name)\\b[^>]*>"
        guard let regex = try? Regex(pattern).ignoresCase() else { return [] }
        return html.matches(of: regex).map { html[$0.range] }
    }

    static func attributes(_ tag: Substring) -> [String: String] {
        guard let regex = try? Regex(#"([a-zA-Z:-]+)\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'>]+))"#) else { return [:] }
        var result: [String: String] = [:]
        for match in tag.matches(of: regex) {
            guard let name = match.output[1].substring?.lowercased() else { continue }
            let value = (2...4).lazy.compactMap { match.output[$0].substring }.first.map(String.init) ?? ""
            result[name] = result[name] ?? decode(value)
        }
        return result
    }

    static func decode(_ value: String) -> String {
        value.replacingOccurrences(of: "&amp;", with: "&").trimmingCharacters(in: .whitespaces)
    }
}
