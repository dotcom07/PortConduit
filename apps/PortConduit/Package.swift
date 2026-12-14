// swift-tools-version: 5.10
import PackageDescription

let package = Package(
    name: "PortConduit",
    platforms: [.macOS(.v14)],
    targets: [
        .executableTarget(
            name: "PortConduit",
            path: "Sources/PortConduit"
        )
    ]
)
