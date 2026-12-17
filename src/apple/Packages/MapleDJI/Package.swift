// swift-tools-version: 6.0
import PackageDescription

let package = Package(
  name: "MapleDJI",
  platforms: [.iOS(.v17), .macOS(.v14)],
  products: [.library(name: "MapleDJI", targets: ["MapleDJI"])],
  targets: [
    .target(name: "MapleDJI"),
    .testTarget(
      name: "MapleDJITests", dependencies: ["MapleDJI"], resources: [.process("Fixtures")]),
  ],
  swiftLanguageModes: [.v5]
)
