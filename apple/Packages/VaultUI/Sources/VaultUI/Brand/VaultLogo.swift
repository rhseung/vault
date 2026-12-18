import SwiftUI

public struct VaultLogo: View {
    public init() {}

    public var body: some View {
        Image("VaultLogo", bundle: .module)
            .resizable()
            .scaledToFit()
            .accessibilityLabel(Text(verbatim: "Vault"))
    }
}
