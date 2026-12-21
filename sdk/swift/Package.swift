// swift-tools-version: 6.2
import PackageDescription

let package = Package(
    name: "VaultSDK",
    platforms: [.macOS(.v26)],
    products: [
        .library(name: "VaultSDK", targets: ["VaultSDK"])
    ],
    targets: [
        .target(name: "VaultSDK"),
        .testTarget(name: "VaultSDKTests", dependencies: ["VaultSDK"]),
    ]
)
