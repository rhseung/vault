#if !os(watchOS)
import VaultKit
import VaultUI

extension SiteIconLoader {
    public static let live = SiteIconLoader(
        cached: { SiteIcons.shared.cached($0).map(SiteIconArt.init) },
        load: { await SiteIcons.shared.icon(for: $0).map(SiteIconArt.init) }
    )
}

extension SiteIconArt {
    init(_ icon: SiteIcon) {
        self.init(image: icon.image, fullBleed: icon.fullBleed)
    }
}
#endif
