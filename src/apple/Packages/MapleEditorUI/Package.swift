// swift-tools-version: 6.1
// MapleEditorUI — the Maple app's own editor views, outside the app target so
// other modules can import them.
//
// MapleTheme holds the app's SwiftUI colour, motion and glass tokens, which
// the editor views and the rest of the app both read. MapleEditorUI holds the
// editor tool views. Nothing in MapleUI or MapleCore may import either.

import PackageDescription

let package = Package(
  name: "MapleEditorUI",
  platforms: [
    .macOS(.v14),
    .iOS("26.0"),
  ],
  products: [
    .library(name: "MapleEditorUI", targets: ["MapleEditorUI"]),
    .library(name: "MapleTheme", targets: ["MapleTheme"]),
  ],
  dependencies: [
    .package(path: "../MapleCore"),
    .package(path: "../MapleUI"),
  ],
  targets: [
    .target(
      name: "MapleTheme",
      dependencies: [.product(name: "MapleEditModel", package: "MapleCore")]
    ),
    .target(
      name: "MapleEditorUI",
      dependencies: [
        "MapleTheme",
        .product(name: "MapleRender", package: "MapleCore"),
        .product(name: "MapleUI", package: "MapleUI"),
      ]
    ),
  ],
  swiftLanguageModes: [.v5]
)
