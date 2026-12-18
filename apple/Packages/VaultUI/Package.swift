// swift-tools-version: 6.2
import PackageDescription

let package = Package(
    name: "VaultUI",
    platforms: [.macOS(.v26), .iOS(.v26), .watchOS(.v26)],
    products: [
        .library(name: "VaultUI", targets: ["VaultUI"])
    ],
    targets: [
        .target(name: "VaultUI"),
        .testTarget(name: "VaultUITests", dependencies: ["VaultUI"]),
    ],
    swiftLanguageModes: [.v6]
)
