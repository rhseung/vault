import ImageIO
import SwiftUI
import UniformTypeIdentifiers
import VaultUI

#if os(macOS)
import AppKit
#endif

struct ItemColorButton: View {
    let model: ItemsModel
    let detail: ItemDetail
    @State private var picking = false
    @State private var choices: IconChoices?

    var body: some View {
        Button {
            choices = model.iconChoices()
            picking = true
        } label: {
            ItemIcon(type: detail.type, title: detail.title, color: detail.color, site: detail.site, icon: detail.icon, size: .header)
        }
        .buttonStyle(.plain)
        .disabled(detail.trashedMs != nil)
        .accessibilityLabel("아이콘")
        .popover(isPresented: $picking, arrowEdge: .bottom) {
            ItemIconPicker(
                item: ItemIconPicker.Item(type: detail.type, title: detail.title, color: detail.color, icon: detail.icon),
                choices: choices ?? IconChoices(sites: [], apps: [], icon: detail.icon),
                paint: { color in
                    picking = false
                    model.paint(color)
                },
                choose: { icon in
                    picking = false
                    model.setIcon(icon)
                }
            )
            .onGlass()
        }
    }
}

struct ItemIconPicker: View {
    struct Item {
        let type: String
        let title: String
        let color: String?
        let icon: String?
    }

    let item: Item
    let choices: IconChoices
    let paint: (String?) -> Void
    let choose: (String?) -> Void
    var staticRendering = false
    @State private var emoji = ""

    private static let columns = Array(repeating: GridItem(.fixed(Tokens.Size.listIcon), spacing: Tokens.Space.grid * 2), count: 4)

    // 첫 웹사이트 아이콘이 기본이라 "기본"이 그 자리를 맡고, 나머지 사이트와 앱을 따로 고를 수 있다.
    private var options: [String?] {
        let custom = item.icon.flatMap { $0.hasPrefix("emoji:") || $0.hasPrefix("image:") ? $0 : nil }
        let sites: [String?] = choices.sites.dropFirst().map { "site:\($0)" }
        let apps: [String?] = choices.apps.map { "app:\($0)" }
        return [nil] + sites + apps + (custom.map { [$0] } ?? [])
    }

    var body: some View {
        VStack(alignment: .leading, spacing: Tokens.Space.grid * 3) {
            ItemColorPalette(type: item.type, title: item.title, current: item.color, pick: paint)
                .padding(-Tokens.Space.grid * 3)
            Hairline()
            LazyVGrid(columns: Self.columns, alignment: .leading, spacing: Tokens.Space.grid * 2) {
                ForEach(Array(options.enumerated()), id: \.offset) { _, option in
                    Button {
                        choose(option)
                    } label: {
                        ItemIcon(type: item.type, title: item.title, color: item.color, site: site(option), icon: option)
                            .overlay {
                                if option == item.icon { SelectionRing() }
                            }
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel(label(option))
                    .accessibilityAddTraits(option == item.icon ? .isSelected : [])
                }
            }
            HStack(spacing: Tokens.Space.grid * 2) {
                if staticRendering {
                    Text("이모지")
                        .foregroundStyle(.surface(Tokens.Colors.textTertiary))
                        .frame(width: 64, alignment: .leading)
                } else {
                    TextField("이모지", text: $emoji)
                        .textFieldStyle(.roundedBorder)
                        .frame(width: 64)
                        .onSubmit {
                            if let icon = IconImage.emoji(emoji) { choose(icon) }
                        }
                }
                #if os(macOS)
                Button("이미지", action: pickImage)
                    .buttonStyle(.capsule())
                #endif
            }
        }
        .padding(Tokens.Space.grid * 3)
    }

    private func site(_ option: String?) -> String? {
        guard let option else { return choices.sites.first }
        return option.hasPrefix("site:") ? String(option.dropFirst(5)) : nil
    }

    private func label(_ option: String?) -> String {
        guard let option else { return "기본" }
        return String(option.drop { $0 != ":" }.dropFirst())
    }

    #if os(macOS)
    private func pickImage() {
        let panel = NSOpenPanel()
        panel.allowedContentTypes = [.image]
        panel.allowsMultipleSelection = false
        guard panel.runModal() == .OK, let url = panel.url, let icon = IconImage.encode(url) else { return }
        choose(icon)
    }
    #endif
}

private struct SelectionRing: View {
    var body: some View {
        RoundedRectangle(cornerRadius: Tokens.Radius.listIcon + 3, style: .continuous)
            .strokeBorder(.token(Tokens.Colors.accent), lineWidth: 2)
            .padding(-3)
    }
}

struct ItemColorPalette: View {
    let type: String
    let title: String
    let current: String?
    let pick: (String?) -> Void

    private static let columns = Array(repeating: GridItem(.fixed(Tokens.Size.listIcon), spacing: Tokens.Space.grid * 2), count: 4)

    var body: some View {
        LazyVGrid(columns: Self.columns, spacing: Tokens.Space.grid * 2) {
            ForEach(ItemSwatch.all) { swatch in
                Button {
                    pick(swatch.id)
                } label: {
                    ItemIcon(type: type, title: title, color: swatch.id)
                        .overlay {
                            if swatch.id == current { SelectionRing() }
                        }
                }
                .buttonStyle(.plain)
                .accessibilityLabel(swatch.name)
                .accessibilityAddTraits(swatch.id == current ? .isSelected : [])
            }
        }
        .padding(Tokens.Space.grid * 3)
    }
}

enum IconImage {
    // 코어가 받는 그림 크기의 상한. 항목 레코드에 그대로 실려 동기화된다.
    static let limit = 24 * 1024

    static func emoji(_ text: String) -> String? {
        guard let first = text.trimmingCharacters(in: .whitespaces).first,
            first.unicodeScalars.contains(where: { $0.properties.isEmojiPresentation || ($0.properties.isEmoji && !$0.isASCII) })
        else { return nil }
        return "emoji:\(first)"
    }

    // 가운데를 정사각형으로 잘라 작게 줄인다. 상한을 넘으면 더 작게 다시 만든다.
    static func encode(_ url: URL) -> String? {
        guard let source = CGImageSourceCreateWithURL(url as CFURL, nil) else { return nil }
        for side in [128, 96, 64] {
            let options: [CFString: Any] = [
                kCGImageSourceCreateThumbnailFromImageAlways: true,
                kCGImageSourceThumbnailMaxPixelSize: side * 2,
                kCGImageSourceCreateThumbnailWithTransform: true,
            ]
            guard let thumbnail = CGImageSourceCreateThumbnailAtIndex(source, 0, options as CFDictionary),
                let square = square(thumbnail, side: side),
                let data = png(square), data.count <= limit
            else { continue }
            return "image:" + data.base64EncodedString()
        }
        return nil
    }

    private static func square(_ image: CGImage, side: Int) -> CGImage? {
        let edge = min(image.width, image.height)
        let crop = CGRect(x: (image.width - edge) / 2, y: (image.height - edge) / 2, width: edge, height: edge)
        guard let cropped = image.cropping(to: crop),
            let context = CGContext(
                data: nil,
                width: side,
                height: side,
                bitsPerComponent: 8,
                bytesPerRow: 0,
                space: CGColorSpace(name: CGColorSpace.sRGB) ?? CGColorSpaceCreateDeviceRGB(),
                bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
            )
        else { return nil }
        context.interpolationQuality = .high
        context.draw(cropped, in: CGRect(x: 0, y: 0, width: side, height: side))
        return context.makeImage()
    }

    private static func png(_ image: CGImage) -> Data? {
        let data = NSMutableData()
        guard let destination = CGImageDestinationCreateWithData(data, UTType.png.identifier as CFString, 1, nil) else { return nil }
        CGImageDestinationAddImage(destination, image, nil)
        return CGImageDestinationFinalize(destination) ? data as Data : nil
    }
}
