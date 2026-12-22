import AppKit
import Foundation
import Testing

@testable import VaultKit

struct SiteIconsTests {
    private let base = URL(string: "https://example.com/login")!

    @Test func ranksTouchIconsAndLargerSizesFirst() {
        let html = """
            <head>
            <link rel="icon" href="/favicon-16.png" sizes="16x16">
            <link rel="mask-icon" href="/mask.svg">
            <link rel="icon" type="image/svg+xml" href="/icon.svg">
            <link rel='icon' href='/favicon-32.png' sizes='32x32'>
            <link rel="apple-touch-icon" href="https://cdn.example.com/touch.png?v=1&amp;x=2">
            <link rel="manifest" href="/site.webmanifest">
            </head>
            """
        let links = IconLinks.parse(html, base: base)
        #expect(
            links.icons.map(\.absoluteString) == [
                "https://cdn.example.com/touch.png?v=1&x=2",
                "https://example.com/favicon-32.png",
                "https://example.com/favicon-16.png",
            ]
        )
        #expect(links.manifest?.absoluteString == "https://example.com/site.webmanifest")
    }

    @Test func followsBaseHref() {
        let html = #"<base href="https://static.example.com/app/"><link rel="shortcut icon" href="fav.png">"#
        #expect(IconLinks.parse(html, base: base).icons.map(\.absoluteString) == ["https://static.example.com/app/fav.png"])
    }

    @Test func readsManifestIconsWithoutMonochrome() {
        let json = Data(
            """
            {"icons":[{"src":"a-192.png","sizes":"192x192"},{"src":"a-512.png","sizes":"512x512"},
            {"src":"mono.png","sizes":"1024x1024","purpose":"monochrome"},{"src":"v.svg","sizes":"any"}]}
            """.utf8
        )
        let icons = IconLinks.manifestIcons(json, base: URL(string: "https://example.com/m/site.webmanifest")!)
        #expect(icons.map(\.absoluteString) == ["https://example.com/m/a-512.png", "https://example.com/m/a-192.png"])
    }

    @Test func fallsBackToWellKnownPathsAndSkipsBrokenImages() async throws {
        let png = try #require(Self.png(side: 64))
        let html = Data(#"<link rel="icon" href="/broken.png">"#.utf8)
        let icons = SiteIcons(directory: FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)) { url in
            switch url.path {
            case "/": (html, url)
            case "/broken.png": (Data("not an image".utf8), url)
            case "/apple-touch-icon.png": (png, url)
            default: nil
            }
        }
        #expect(await icons.icon(host: "Example.com") == png)
        #expect(await icons.icon(host: "not a host") == nil)
    }

    @Test func prefersALargerIconOverASmallFirstMatch() async throws {
        let small = try #require(Self.png(side: 32))
        let large = try #require(Self.png(side: 180))
        let html = Data(#"<link rel="icon" href="/small.png">"#.utf8)
        let icons = SiteIcons(directory: FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)) { url in
            switch url.path {
            case "/": (html, url)
            case "/small.png": (small, url)
            case "/apple-touch-icon.png": (large, url)
            default: nil
            }
        }
        #expect(await icons.icon(host: "example.com") == large)
    }

    @Test func rejectsTinyIcons() async throws {
        let tiny = try #require(Self.png(side: 8))
        let icons = SiteIcons(directory: FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)) { url in
            url.path == "/favicon.ico" ? (tiny, url) : nil
        }
        #expect(await icons.icon(host: "example.com") == nil)
    }

    private static func png(side: Int) -> Data? {
        let image = NSImage(size: NSSize(width: side, height: side), flipped: false) { rect in
            NSColor.systemGreen.setFill()
            rect.fill()
            return true
        }
        guard let tiff = image.tiffRepresentation, let bitmap = NSBitmapImageRep(data: tiff) else { return nil }
        return bitmap.representation(using: .png, properties: [:])
    }
}
