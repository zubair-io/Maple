// swift-tools-version: 6.1
// MapleConsumerCheck — a stand-in for a second app (#6314).
//
// It builds the editor and the library from the view modules the way an
// app other than Maple would: as a separate package, so only `public` API is
// in reach, with plain `import`. If a view a second app needs cannot be built
// from here, this package stops compiling. It ships in no product.

import PackageDescription

let package = Package(
  name: "MapleConsumerCheck",
  platforms: [
    .macOS(.v14),
    .iOS("26.0"),
  ],
  products: [
    .library(name: "MapleConsumerCheck", targets: ["MapleConsumerCheck"])
  ],
  dependencies: [
    .package(path: "../MapleCore"),
    .package(path: "../MapleEditorUI"),
  ],
  targets: [
    .target(
      name: "MapleConsumerCheck",
      dependencies: [
        .product(name: "MapleLibrary", package: "MapleCore"),
        .product(name: "MapleCanvasUI", package: "MapleEditorUI"),
        .product(name: "MapleEditorUI", package: "MapleEditorUI"),
        .product(name: "MapleLibraryUI", package: "MapleEditorUI"),
      ]
    ),
    .testTarget(
      name: "MapleConsumerCheckTests",
      dependencies: ["MapleConsumerCheck"]
    ),
  ],
  swiftLanguageModes: [.v5]
)
