import SwiftUI
import VaultUI

public struct ItemsView: View {
    public init() {}

    public var body: some View {
        List {}
            .listStyle(.plain)
            .environment(\.defaultMinListRowHeight, Tokens.Space.row)
    }
}
