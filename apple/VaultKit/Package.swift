// swift-tools-version: 6.2
import PackageDescription

// 앱들이 함께 쓰는 Swift 층. vault-core(Rust)를 UniFFI로 감싼 바인딩과 디자인 토큰이 여기 들어온다(docs/architecture.md 3절).
let package = Package(
    name: "VaultKit",
    platforms: [.macOS(.v26), .iOS(.v26), .watchOS(.v26)],
    products: [
        .library(name: "VaultKit", targets: ["VaultKit"])
    ],
    targets: [
        .target(name: "VaultKit"),
        .testTarget(name: "VaultKitTests", dependencies: ["VaultKit"]),
    ],
    swiftLanguageModes: [.v6]
)
