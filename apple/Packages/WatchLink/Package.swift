// swift-tools-version: 6.2
import PackageDescription

// 워치는 VaultCore(Rust)를 링크하지 않는다. 아이폰과 워치가 주고받는 형식과 워치가 혼자 하는 계산만 둔다.
let package = Package(
    name: "WatchLink",
    platforms: [.macOS(.v26), .iOS(.v26), .watchOS(.v26)],
    products: [
        .library(name: "WatchLink", targets: ["WatchLink"])
    ],
    targets: [
        .target(name: "WatchLink"),
        .testTarget(name: "WatchLinkTests", dependencies: ["WatchLink"]),
    ],
    swiftLanguageModes: [.v6]
)
