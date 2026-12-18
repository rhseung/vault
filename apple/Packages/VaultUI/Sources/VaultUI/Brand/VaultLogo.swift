import SwiftUI

public struct VaultLogo: View {
    public init() {}

    public var body: some View {
        Image("VaultLogo", bundle: .module)
            .resizable()
            .aspectRatio(contentMode: .fit)
            .accessibilityLabel(Text(verbatim: "Vault"))
    }
}
