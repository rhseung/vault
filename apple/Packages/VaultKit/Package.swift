// swift-tools-version: 6.2
import PackageDescription

// VaultCoreFFI.xcframework와 VaultCore/generated는 scripts/build-vaultcore가 만든다.
let package = Package(
    name: "VaultKit",
    platforms: [.macOS(.v26), .iOS(.v26), .watchOS(.v26)],
    products: [
        .library(name: "VaultKit", targets: ["VaultKit"])
    ],
    targets: [
        .binaryTarget(name: "VaultCoreFFI", path: "Frameworks/VaultCoreFFI.xcframework"),
        .target(
            name: "VaultCore",
            dependencies: ["VaultCoreFFI"],
            swiftSettings: [.swiftLanguageMode(.v5)]
        ),
        .target(name: "VaultKit", dependencies: ["VaultCore"]),
        .testTarget(name: "VaultKitTests", dependencies: ["VaultKit", "VaultCore"]),
    ],
    swiftLanguageModes: [.v6]
)
