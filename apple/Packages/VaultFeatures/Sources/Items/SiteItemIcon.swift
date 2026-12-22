import SwiftUI
import VaultKit
import VaultUI

#if canImport(AppKit)
import AppKit
#elseif canImport(UIKit)
import UIKit
#endif

// 웹사이트가 있는 아이템은 그 사이트의 로고를 쓰고, 받기 전이나 못 받으면 원래 아이콘을 그린다.
struct SiteItemIcon: View {
    let type: String
    let title: String
    var color: String?
    var size: ItemIcon.Size = .list
    let website: String?

    @State private var image: Image?

    var body: some View {
        ItemIcon(type: type, title: title, color: color, size: size, image: image)
            .task(id: website) {
                image = nil
                guard let website, let data = await SiteIcons.shared.icon(host: website) else { return }
                image = Self.image(data)
            }
    }

    static func image(_ data: Data) -> Image? {
        #if canImport(AppKit)
        NSImage(data: data).map(Image.init(nsImage:))
        #elseif canImport(UIKit)
        UIImage(data: data).map(Image.init(uiImage:))
        #endif
    }
}
