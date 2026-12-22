import SwiftUI

// ScrollView는 내용이 좁으면 가운데에 놓는다. 너비를 채우는 카드가 없는 화면만 가운데로 밀리므로 화면의 세로 스크롤은 이것만 쓴다.
public struct PaneScroll<Content: View>: View {
    private let scrolls: Bool
    private let content: Content

    // scrolls를 끄면 ImageRenderer용으로 스크롤 없이 같은 배치를 그린다.
    public init(scrolls: Bool = true, @ViewBuilder content: () -> Content) {
        self.scrolls = scrolls
        self.content = content()
    }

    public var body: some View {
        if scrolls {
            ScrollView { filled }
        } else {
            VStack(spacing: 0) {
                filled
                Spacer(minLength: 0)
            }
        }
    }

    private var filled: some View {
        VStack(alignment: .leading, spacing: 0) { content }
            .frame(maxWidth: .infinity, alignment: .topLeading)
    }
}
