// swift-tools-version: 5.10
// MapleUI — the shared, cross-platform Maple design system (Apple package).
//
// Deliberately dependency-free: no MapleCore import, no third-party SPM
// packages. Real sibling apps (SugarMaple, MapleRecorder, MapleBricks) are
// meant to consume this package directly, so it cannot pull in anything
// Maple-app-specific. See docs/superpowers/specs/2026-08-22-maple-ui-design-system-design.md §3.
//
// Contracts: docs/design/maple-ui/components/*.md. Catalog:
// docs/unified-component-catalog.md.
//
// One target per tier of the catalog, each depending only on the tiers
// before it: atoms, molecules, templates, organisms, pages. MapleUI is the
// umbrella that re-exports them; MapleUIGallery is the specimen browser and
// is linked separately.

import PackageDescription

let tiers: [Target.Dependency] = [
  "MapleUIAtoms", "MapleUIMolecules", "MapleUITemplates", "MapleUIOrganisms",
]

let package = Package(
  name: "MapleUI",
  platforms: [
    .macOS(.v14),
    .iOS(.v17),
  ],
  products: [
    .library(name: "MapleUI", targets: ["MapleUI"]),
    .library(name: "MapleUIAtoms", targets: ["MapleUIAtoms"]),
    .library(name: "MapleUIMolecules", targets: ["MapleUIMolecules"]),
    .library(name: "MapleUITemplates", targets: ["MapleUITemplates"]),
    .library(name: "MapleUIOrganisms", targets: ["MapleUIOrganisms"]),
    .library(name: "MapleUIPages", targets: ["MapleUIPages"]),
    .library(name: "MapleUIGallery", targets: ["MapleUIGallery"]),
  ],
  targets: [
    .target(
      name: "MapleUIAtoms",
      resources: [.copy("Resources/MaterialSymbols")]
    ),
    .target(name: "MapleUIMolecules", dependencies: ["MapleUIAtoms"]),
    .target(name: "MapleUITemplates", dependencies: ["MapleUIAtoms", "MapleUIMolecules"]),
    .target(
      name: "MapleUIOrganisms",
      dependencies: ["MapleUIAtoms", "MapleUIMolecules", "MapleUITemplates"]
    ),
    .target(name: "MapleUIPages", dependencies: tiers),
    .target(name: "MapleUIGallery", dependencies: tiers + ["MapleUIPages"]),
    .target(name: "MapleUI", dependencies: tiers + ["MapleUIPages"]),
    .testTarget(
      name: "MapleUITests",
      dependencies: ["MapleUI", "MapleUIGallery"]
    ),
  ]
)
