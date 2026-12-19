// swift-tools-version: 6.2
import Foundation
import PackageDescription

// Sources/ 아래 폴더 하나가 기능 하나다. 폴더를 추가하면 타깃과 제품이 생기고, Tests/<기능>Tests가 있으면 테스트도 붙는다.
let root = URL(fileURLWithPath: #filePath).deletingLastPathComponent()

func folders(_ path: String) -> [String] {
    let url = root.appendingPathComponent(path)
    let names = (try? FileManager.default.contentsOfDirectory(atPath: url.path)) ?? []
    return names.filter { !$0.hasPrefix(".") }.sorted()
}

let features = folders("Sources")
let tests = Set(folders("Tests"))

let package = Package(
    name: "VaultFeatures",
    platforms: [.macOS(.v26), .iOS(.v26), .watchOS(.v26)],
    products: features.map { .library(name: $0, targets: [$0]) },
    dependencies: [
        .package(path: "../VaultKit"),
        .package(path: "../VaultUI"),
    ],
    targets: features.flatMap { feature -> [Target] in
        let target = Target.target(name: feature, dependencies: ["VaultKit", "VaultUI"])
        guard tests.contains("\(feature)Tests") else { return [target] }
        let testTarget = Target.testTarget(
            name: "\(feature)Tests",
            dependencies: [
                .target(name: feature),
                .product(name: "VaultKit", package: "VaultKit"),
                .product(name: "VaultUI", package: "VaultUI"),
            ]
        )
        return [target, testTarget]
    },
    swiftLanguageModes: [.v6]
)
