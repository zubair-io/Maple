// swift-tools-version: 6.1
// MapleEditorUI — the Maple app's own editor views, outside the app target so
// other modules can import them.
//
// MapleTheme holds the app's SwiftUI colour, motion and glass tokens, which
// every view module and the app read. MapleCanvasUI holds the image canvas
// and the pieces the editor and the library both show around it. MapleEditorUI
// holds the editor tool views and MapleLibraryUI the library views; neither
// imports the other. Nothing in MapleUI or MapleCore may import any of these.

import PackageDescription

let package = Package(
  name: "MapleEditorUI",
  platforms: [
    .macOS(.v14),
    .iOS("26.0"),
  ],
  products: [
    .library(name: "MapleEditorUI", targets: ["MapleEditorUI"]),
    .library(name: "MapleCanvasUI", targets: ["MapleCanvasUI"]),
    .library(name: "MapleLibraryUI", targets: ["MapleLibraryUI"]),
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
      name: "MapleCanvasUI",
      dependencies: [
        "MapleTheme",
        .product(name: "MapleRender", package: "MapleCore"),
        .product(name: "MapleSourcePhotos", package: "MapleCore"),
        .product(name: "MapleUI", package: "MapleUI"),
      ]
    ),
    .target(
      name: "MapleLibraryUI",
      dependencies: [
        "MapleTheme",
        "MapleCanvasUI",
        .product(name: "MapleLibrary", package: "MapleCore"),
        .product(name: "MapleRender", package: "MapleCore"),
        .product(name: "MapleUI", package: "MapleUI"),
      ]
    ),
    .target(
      name: "MapleEditorUI",
      dependencies: [
        "MapleTheme",
        "MapleCanvasUI",
        .product(name: "MapleRender", package: "MapleCore"),
        .product(name: "MapleUI", package: "MapleUI"),
      ]
    ),
  ],
  swiftLanguageModes: [.v5]
)
