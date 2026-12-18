# Unified Component Catalog

> **Windows:** the Windows details here describe the WinUI app, which was removed in #6716. The Windows app is now the Rust desktop shell (`src/desktop`, see [windows.md](windows.md)). Restating this document for it is tracked in #6717.

Maple UI is one design system implemented three times: as Angular components in `src/web/projects/maple-ui/src/lib/ui/`, as SwiftUI views in `src/apple/Packages/MapleUI/Sources/` (one module per tier: `MapleUIAtoms`, `MapleUIMolecules`, `MapleUITemplates`, `MapleUIOrganisms`, `MapleUIPages`, behind the `MapleUI` umbrella), and as WinUI controls in `src/windows/Maple.WinUI/MapleUI/`. Every element appears once here, under a design name, grouped by **what it is** rather than which product it came from. 164 elements are implemented somewhere. Windows carries nearly all of them. Web and Apple carry far fewer, because Maple keeps on those platforms only what its own apps use (§ Gaps, § Totals).

Elements are grouped in dependency order: **atoms** depend on nothing, **molecules L1** are built only from atoms, **molecules L2** add earlier molecules, **templates** are regions with no content, **organisms** are built from molecules, and **pages** are a template plus organisms. The directory layout on all three platforms mirrors those tiers, and so do the gallery apps.

The order is enforced, not only described. `tools/check_module_layers.py` (the `ui-architecture` job in `.github/workflows/cross.yml`, and a lefthook pre-commit step) fails when an Apple or Web component uses a component from a later tier, when MapleUI imports the editor core, or when the editor core imports SwiftUI or MapleUI. A Web directory takes the tier of its row in this catalog, or of the Apple component with the same name when it has no row. `tools/check_duplicate_components.py` fails when a SwiftUI view in the app target does the same job as a MapleUI component (`ToneCurveSection` beside `MuiToneCurvePanel`): one component per job. Violations that predate the checks are listed in `tools/module-layers-baseline.txt` and `tools/duplicate-components-baseline.txt`; both lists may only shrink.

Colour, spacing, radius, and type tokens are not authored per platform. They live in `src/raw-pipeline/raw-core/src/ui_tokens.rs` and `tools/codegen.sh` emits them to SCSS, TypeScript, two Swift copies, and `src/windows/Maple.WinUI/Themes/Tokens.xaml`; the `codegen-drift` job in `.github/workflows/cross.yml` fails on any divergence.

---

## Contracts

Forty-three components have a written behavioural contract under `docs/design/maple-ui/components/` — every atom, plus List Row, Select, and Vectorscope (the first Molecules-L1 contract, and the first in the histogram/waveform/parade "data plot" family — see that contract's Accessibility section for why the rest of the family stays uncontracted). Each contract states the tier and then the sections `tools/check-maple-ui-contracts.sh` requires: **Purpose**, **Variants**, **States**, **Tokens used**, **Props**, **Accessibility**. A missing or empty section fails the `maple-ui-contracts` job in `.github/workflows/cross.yml` (which also runs the checker's own self-test, `tools/check-maple-ui-contracts.test.sh`).

```bash
bash tools/check-maple-ui-contracts.sh
```

The contract is authoritative over this catalog when the two disagree. `mui-button.component.ts` documents one such case in a header comment: the catalog historically listed five button variants, the contract defines four (its "secondary" already reads as an outlined button), and the implementation follows the contract.

Contracts are also served to readers. `src/web/scripts/sync-maple-ui-docs.mjs` copies them into `maple-syrup`'s public assets — as a gitignored build artifact, refreshed by the `prestart:syrup` / `prebuild:syrup` hooks — where `MapleUiDocsService` fetches them and renders them beside the live components.

## Galleries

Each platform ships a developer-facing specimen gallery that renders every tier:

| Platform | Where                                                                        | How to open                                |
| -------- | ---------------------------------------------------------------------------- | ------------------------------------------ |
| Web      | `src/web/projects/maple-syrup/src/app/maple-ui-page/`                        | route `/maple-ui` in the `maple-syrup` app |
| Apple    | `src/apple/Packages/MapleUI/Sources/MapleUIGallery/MapleUIGalleryView.swift` | the "Maple UI" tab in Settings             |
| Windows  | `src/windows/Maple.WinUI/MapleUI/Gallery/MuiGalleryWindow.*`                 | Ctrl+Shift+G from the main window          |

These are design tools, not product surfaces.

## Gaps

Four single rows are not implemented everywhere, and one group of rows is absent from Web and Apple.

- **Notes components** — 30 rows marked `—` under both Web and Apple, and Command Menu under Apple only (the Web editor uses it): Avatar; Audio Player, Avatar Group, Bubble Menu and Connection Graph; Bot Output, Chat Message, Embed Shell, Endpoint Form, Event Popover, Response Viewer, Suggestion Preview, To-do Popover and Typing Indicator; Backlinks Panel, Card Detail Modal, Chat, Kanban Board, Notification Feed, Rich Text Editor, Share Modal, Structured Data Editor, Template Gallery Modal, Thread Panel, Version History Panel and Whiteboard Canvas; and the Board, Chat, Document and Notifications pages. Only a notes app needs them and no Maple app used them, so they were removed from Maple's Web library and Apple package (#6336); Just Maple carries its own copies.
- **Server screens, look-alikes, shells and pages** — the rows marked `—` under Web and Apple for the server and admin screens (device list, user management, setup wizard, pipeline monitor, diagnostics, the enrichment rows and so on), for the photo components the editor and library build themselves (collection grid, timeline, image canvas, map surface, the adjustment and colour panels, the batch modals and so on), for most of the seven templates, and for every page. No Maple app reached any of them outside the galleries, so they were removed from Maple's Web library and Apple package (#6337); Just Maple carries its own copies. Generic atoms and small generic pieces stay even where nothing uses them yet.

- **Toggle** — an atom, contract written, implemented only on Apple (`Atoms/MuiToggle.swift`). No `mui-toggle` component on web and no `MuiToggle.cs` on Windows. The contract draws the line against Checkbox precisely: Toggle is for a preference that takes effect the instant it flips; a control whose change waits for a separate Save is a Checkbox.
- **Crop Overlay** — an organism on Web and Windows, and deliberately absent from Apple's Maple UI. The Apple editor's overlay is drawn by the core overlay renderer and lives in MapleEditorUI; a second SwiftUI drawing in Maple UI would be a duplicate of it. The contract describes the editor's overlay.
- **Tone Curve Panel** — an organism on Web and Windows, and deliberately absent from Apple's Maple UI, for the same reason as Crop Overlay: the Apple editor's panel is bound to the core's curve evaluator and curve operations and lives in MapleEditorUI. The contract describes the editor's panel.
- **Select** — an atom with a written contract and a native HTML implementation on Web. The contract describes a single-choice dropdown for short, fixed option sets, distinct from the searchable Command Menu molecule.

Some rows are implemented everywhere but behave differently: where the Apple editor's view became the shared Maple UI component (#6309), Apple is ahead of Web. Each such component's contract lists the differences, and #6310 tracks bringing Web to match, one row per component.

Web additionally carries four internal sub-components that the other platforms fold into their parent: `mui-export-options-fields`, `mui-rating-flags-display`, `mui-rating-flags-selector`, and `mui-tree-row-chevron`. They are implementation detail, not catalog entries.

## Tests

Coverage exists on all three platforms but tests different things. Web has 71 spec files under `lib/ui/` running in `ng test`. Apple has 50 test files in `src/apple/Packages/MapleUI/Tests/MapleUITests/`. Windows has 93 in `src/windows/Maple.WinUI.Tests/`, run by `dotnet test` in `.github/workflows/windows.yml` — and note the shape: because a WinUI control can't be exercised headlessly, the Windows implementation splits pure logic into sibling `*Math`, `*Logic`, and `*Reducer` files (`MuiSliderMath.cs`, `MuiInlineEditLogic.cs`, `MuiBrowsePageReducer.cs`) and the tests target those. Apple uses the same trick for its geometry helpers under `Internal/`.

---

## 1. Atoms

Nothing depends on anything else. Every atom has a contract.

| Component        | Web | Apple | Windows | Contract                                                              |
| ---------------- | :-: | :---: | :-----: | --------------------------------------------------------------------- |
| Action Button    |  ✓  |   ✓   |    ✓    | [action-button.md](design/maple-ui/components/action-button.md)       |
| Avatar           |  —  |   —   |    ✓    | [avatar.md](design/maple-ui/components/avatar.md)                     |
| Badge            |  ✓  |   ✓   |    ✓    | [badge.md](design/maple-ui/components/badge.md)                       |
| Button           |  ✓  |   ✓   |    ✓    | [button.md](design/maple-ui/components/button.md)                     |
| Canvas Surface   |  ✓  |   ✓   |    ✓    | [canvas-surface.md](design/maple-ui/components/canvas-surface.md)     |
| Checkbox         |  ✓  |   ✓   |    ✓    | [checkbox.md](design/maple-ui/components/checkbox.md)                 |
| Divider          |  ✓  |   ✓   |    ✓    | [divider.md](design/maple-ui/components/divider.md)                   |
| Icon             |  ✓  |   ✓   |    ✓    | [icon.md](design/maple-ui/components/icon.md)                         |
| Image            |  ✓  |   ✓   |    ✓    | [image.md](design/maple-ui/components/image.md)                       |
| Input            |  ✓  |   ✓   |    ✓    | [input.md](design/maple-ui/components/input.md)                       |
| Link             |  ✓  |   ✓   |    ✓    | [link.md](design/maple-ui/components/link.md)                         |
| List             |  ✓  |   ✓   |    ✓    | [list.md](design/maple-ui/components/list.md)                         |
| Progress         |  ✓  |   ✓   |    ✓    | [progress.md](design/maple-ui/components/progress.md)                 |
| QR Code          |  ✓  |   ✓   |    ✓    | [qr-code.md](design/maple-ui/components/qr-code.md)                   |
| Remote Image     |  ✓  |   ✓   |    ✓    | [remote-image.md](design/maple-ui/components/remote-image.md)         |
| Segmented Toggle |  ✓  |   ✓   |    ✓    | [segmented-toggle.md](design/maple-ui/components/segmented-toggle.md) |
| Select           |  ✓  |   —   |    —    | [select.md](design/maple-ui/components/select.md)                     |
| Spinner          |  ✓  |   ✓   |    ✓    | [spinner.md](design/maple-ui/components/spinner.md)                   |
| Stat             |  ✓  |   ✓   |    ✓    | [stat.md](design/maple-ui/components/stat.md)                         |
| Status Text      |  ✓  |   ✓   |    ✓    | [status-text.md](design/maple-ui/components/status-text.md)           |
| Text             |  ✓  |   ✓   |    ✓    | [text.md](design/maple-ui/components/text.md)                         |
| Timestamp        |  ✓  |   ✓   |    ✓    | [timestamp.md](design/maple-ui/components/timestamp.md)               |
| Toast            |  ✓  |   ✓   |    ✓    | [toast.md](design/maple-ui/components/toast.md)                       |
| Toggle           |  —  |   ✓   |    —    | [toggle.md](design/maple-ui/components/toggle.md)                     |

22 on each platform (Avatar is on Windows only, Select on Web only, Toggle on Apple only); 24 contracted.

## 2. Molecules — Level 1

Built only from atoms. Web: `lib/ui/<name>/`, re-exported through `molecules1-lane-a.ts` and `molecules1-lane-b.ts`. Apple: `Molecules/`. Windows: `MapleUI/Molecules/`.

| Component           | Web | Apple | Windows | Contract                                                                    |
| ------------------- | :-: | :---: | :-----: | --------------------------------------------------------------------------- |
| 2-D Pad             |  ✓  |   ✓   |    ✓    | —                                                                           |
| Audio Player        |  —  |   —   |    ✓    | —                                                                           |
| Avatar Group        |  —  |   —   |    ✓    | —                                                                           |
| Banner              |  ✓  |   ✓   |    ✓    | —                                                                           |
| Bubble Menu         |  —  |   —   |    ✓    | —                                                                           |
| Chip Row            |  ✓  |   ✓   |    ✓    | —                                                                           |
| Code Block          |  —  |   —   |    ✓    | —                                                                           |
| Collapsible         |  ✓  |   ✓   |    ✓    | —                                                                           |
| Color Wheel         |  —  |   ✓   |    ✓    | [color-wheel.md](design/maple-ui/components/color-wheel.md)                 |
| Command Menu        |  ✓  |   —   |    ✓    | —                                                                           |
| Connection Graph    |  —  |   —   |    ✓    | —                                                                           |
| Context Menu        |  ✓  |   ✓   |    ✓    | —                                                                           |
| Curve Plot          |  —  |   ✓   |    ✓    | —                                                                           |
| Drag Bar            |  ✓  |   ✓   |    ✓    | [drag-bar.md](design/maple-ui/components/drag-bar.md)                       |
| Drag Preview        |  ✓  |   ✓   |    ✓    | —                                                                           |
| Empty State         |  ✓  |   ✓   |    ✓    | —                                                                           |
| Form Field          |  ✓  |   ✓   |    ✓    | —                                                                           |
| Frame-time HUD      |  ✓  |   ✓   |    ✓    | —                                                                           |
| Heatmap Layer       |  —  |   —   |    ✓    | —                                                                           |
| Histogram           |  ✓  |   ✓   |    ✓    | —                                                                           |
| Inline Rename Field |  ✓  |   ✓   |    ✓    | [inline-rename-field.md](design/maple-ui/components/inline-rename-field.md) |
| Label-Value Grid    |  ✓  |   ✓   |    ✓    | —                                                                           |
| List Row            |  ✓  |   ✓   |    ✓    | [list-row.md](design/maple-ui/components/list-row.md)                       |
| Living Slider       |  ✓  |   ✓   |    ✓    | [living-slider.md](design/maple-ui/components/living-slider.md)             |
| Map Annotation      |  —  |   —   |    ✓    | —                                                                           |
| Page Header         |  ✓  |   ✓   |    ✓    | —                                                                           |
| Parade              |  ✓  |   ✓   |    ✓    | —                                                                           |
| Popover             |  ✓  |   ✓   |    ✓    | —                                                                           |
| Preview Image       |  —  |   —   |    ✓    | —                                                                           |
| Rating & Flags      |  ✓  |   ✓   |    ✓    | —                                                                           |
| Search Bar          |  ✓  |   ✓   |    ✓    | —                                                                           |
| Slider              |  ✓  |   ✓   |    ✓    | [slider.md](design/maple-ui/components/slider.md)                           |
| Suggestion Menu     |  —  |   —   |    ✓    | —                                                                           |
| Tabs                |  ✓  |   ✓   |    ✓    | —                                                                           |
| Toast Container     |  ✓  |   ✓   |    ✓    | —                                                                           |
| Toolbar             |  ✓  |   ✓   |    ✓    | —                                                                           |
| Tree Row            |  ✓  |   ✓   |    ✓    | —                                                                           |
| Value Chip          |  ✓  |   ✓   |    ✓    | —                                                                           |
| Value HUD           |  ✓  |   ✓   |    ✓    | —                                                                           |
| Vectorscope         |  ✓  |   ✓   |    ✓    | [vectorscope.md](design/maple-ui/components/vectorscope.md)                 |
| Video Player        |  —  |   —   |    ✓    | —                                                                           |
| Waveform            |  ✓  |   ✓   |    ✓    | —                                                                           |

42 elements, complete on Windows; 30 on Web, 31 on Apple.

## 3. Molecules — Level 2

Atoms plus Level 1 molecules. Apple: `MoleculesL2/`. Windows: `MapleUI/MoleculesL2/`.

| Component          | Web | Apple | Windows | Contract                                                          |
| ------------------ | :-: | :---: | :-----: | ----------------------------------------------------------------- |
| Bot Output         |  —  |   —   |    ✓    | —                                                                 |
| Card               |  ✓  |   ✓   |    ✓    | —                                                                 |
| Chat Message       |  —  |   —   |    ✓    | —                                                                 |
| Description Field  |  —  |   —   |    ✓    | —                                                                 |
| Dialog             |  ✓  |   ✓   |    ✓    | —                                                                 |
| Embed Shell        |  —  |   —   |    ✓    | —                                                                 |
| Endpoint Form      |  —  |   —   |    ✓    | —                                                                 |
| Event Popover      |  —  |   —   |    ✓    | —                                                                 |
| Faces Row          |  —  |   —   |    ✓    | —                                                                 |
| Filmstrip Rail     |  —  |   ✓   |    ✓    | [filmstrip-rail.md](design/maple-ui/components/filmstrip-rail.md) |
| Filmstrip Row      |  —  |   ✓   |    ✓    | [filmstrip-row.md](design/maple-ui/components/filmstrip-row.md)   |
| Keyword Row        |  ✓  |   ✓   |    ✓    | —                                                                 |
| Media Cell         |  ✓  |   —   |    ✓    | —                                                                 |
| Place Row          |  —  |   —   |    ✓    | —                                                                 |
| Preview List       |  —  |   —   |    ✓    | —                                                                 |
| Progress Step      |  ✓  |   ✓   |    ✓    | —                                                                 |
| QR Scanner         |  —  |   —   |    ✓    | —                                                                 |
| Response Viewer    |  —  |   —   |    ✓    | —                                                                 |
| Settings Row       |  ✓  |   ✓   |    ✓    | —                                                                 |
| Suggestion Preview |  —  |   —   |    ✓    | —                                                                 |
| To-do Popover      |  —  |   —   |    ✓    | —                                                                 |
| Transcript Block   |  —  |   —   |    ✓    | —                                                                 |
| Typing Indicator   |  —  |   —   |    ✓    | —                                                                 |
| Vision Row         |  —  |   —   |    ✓    | —                                                                 |

24 elements, complete on Windows; 6 on Web, 7 on Apple. 66 molecules in total.

## 4. Templates

Regions only, no content. Apple: `Templates/`. Windows: `MapleUI/Templates/`. Every modal organism sits on Overlay Shell, so templates are built before organisms.

| Component      | Regions                        | Web | Apple | Windows |
| -------------- | ------------------------------ | :-: | :---: | :-----: |
| App Shell      | navigation · content · overlay |  —  |   —   |    ✓    |
| Drawer Shell   | scrim · panel                  |  —  |   —   |    ✓    |
| Overlay Shell  | scrim · header · body · footer |  ✓  |   ✓   |    ✓    |
| Settings Shell | section nav · pane             |  —  |   —   |    ✓    |
| Sheet Shell    | scrim · grab handle · body     |  ✓  |   —   |    ✓    |
| Split Layout   | sidebar · center · detail      |  —  |   —   |    ✓    |
| Tab Shell      | tab bar · content              |  —  |   —   |    ✓    |

## 5. Organisms

Built from molecules. Apple splits these across `Organisms/` and `OrganismsB/`; web across `organisms-lane-a.ts` and `organisms-lane-b.ts`; Windows keeps one `MapleUI/Organisms/` directory.

| Component              | Web | Apple | Windows |
| ---------------------- | :-: | :---: | :-----: |
| Adjustments Panel      |  —  |   —   |    ✓    |
| Backlinks Panel        |  —  |   —   |    ✓    |
| Backup Monitor         |  —  |   —   |    ✓    |
| Batch Metadata Modal   |  —  |   —   |    ✓    |
| Batch Rename Modal     |  —  |   —   |    ✓    |
| Card Detail Modal      |  —  |   —   |    ✓    |
| Chat                   |  —  |   —   |    ✓    |
| Collection Grid        |  —  |   —   |    ✓    |
| Color Grading Panel    |  —  |   ✓   |    ✓    |
| Control Surface        |  —  |   —   |    ✓    |
| Crop Overlay           |  —  |   —   |    ✓    |
| Crop Toolbar           |  ✓  |   ✓   |    ✓    |
| Device List            |  —  |   —   |    ✓    |
| Diagnostics            |  —  |   —   |    ✓    |
| Enrichment Panel       |  —  |   —   |    ✓    |
| Export Modal           |  ✓  |   —   |    ✓    |
| Film Panel             |  —  |   ✓   |    ✓    |
| Filmstrip              |  —  |   —   |    ✓    |
| Filter Panel           |  —  |   —   |    ✓    |
| HSL Panel              |  —  |   ✓   |    ✓    |
| Image Canvas           |  —  |   —   |    ✓    |
| Info Panel             |  —  |   —   |    ✓    |
| Inspector Panel        |  —  |   —   |    ✓    |
| Kanban Board           |  —  |   —   |    ✓    |
| Library Picker Modal   |  —  |   —   |    ✓    |
| List View              |  —  |   —   |    ✓    |
| Map Surface            |  —  |   —   |    ✓    |
| Mask Overlay           |  ✓  |   —   |    ✓    |
| Mask Panel             |  ✓  |   —   |    ✓    |
| Mobile Control Bar     |  —  |   —   |    ✓    |
| Move To Modal          |  —  |   ✓   |    ✓    |
| Notification Feed      |  —  |   —   |    ✓    |
| Pair Device Modal      |  —  |   —   |    ✓    |
| Panorama Merge Modal   |  —  |   —   |    ✓    |
| Pipeline Monitor       |  —  |   —   |    ✓    |
| Presets Panel          |  ✓  |   ✓   |    ✓    |
| Preview Surface        |  —  |   —   |    ✓    |
| Result Report Modal    |  —  |   —   |    ✓    |
| Rich Text Editor       |  —  |   —   |    ✓    |
| Scopes Panel           |  ✓  |   ✓   |    ✓    |
| Search                 |  —  |   —   |    ✓    |
| Search Results         |  —  |   —   |    ✓    |
| Selective Paste Modal  |  ✓  |   —   |    ✓    |
| Settings Section       |  —  |   —   |    ✓    |
| Setup Wizard           |  —  |   —   |    ✓    |
| Share Modal            |  —  |   —   |    ✓    |
| Sidebar                |  —  |   —   |    ✓    |
| Structured Data Editor |  —  |   —   |    ✓    |
| Template Gallery Modal |  —  |   —   |    ✓    |
| Thread Panel           |  —  |   —   |    ✓    |
| Timeline               |  —  |   —   |    ✓    |
| Tone Curve Panel       |  —  |   —   |    ✓    |
| Tool Dock              |  ✓  |   ✓   |    ✓    |
| User Management        |  —  |   —   |    ✓    |
| Version History Panel  |  —  |   —   |    ✓    |
| Whiteboard Canvas      |  —  |   —   |    ✓    |

56 elements, complete on Windows; 8 on Web, 8 on Apple. Mask Overlay and Mask Panel (the local-adjustment surfaces, `docs/design/maple-ui/components/mask-overlay.md` / `mask-panel.md`) shipped on the web first (#1541); Windows ships them in the design system as `MuiMaskOverlay` / `MuiMaskPanel`, wired to the production Mask tool (`MainWindow.Mask.cs`), and the Apple product surfaces live in the app target (`Views/Masks/MaskOverlay.swift`, `MaskPanel.swift`) rather than the MapleUI package, which is what the Apple `—` above records. Crop Overlay has an Apple `—` for a related reason: the Apple editor's overlay (`CropOverlay` in MapleEditorUI) is the only one, its mask, frame, grid and handles are drawn by the core overlay renderer, and Maple UI does not depend on the core, so the package carries no second SwiftUI drawing of it ([crop-overlay.md](design/maple-ui/components/crop-overlay.md)). Tone Curve Panel is the same case: the Apple editor's panel (`ToneCurveSection` in MapleEditorUI) draws its curve through the port of the core curve evaluator and edits it through the core's curve operations, so it stays in the editor module and Maple UI carries no second panel ([tone-curve-panel.md](design/maple-ui/components/tone-curve-panel.md)).

### Panorama Merge Modal: Web seam regions

The Self Hosted merge dialog (`pano/pano-dialog.component.*`, in Just Maple's copy of `maple-common`) composes the existing preview with
`pano/seam-editor/pano-seam-editor.component.*`. This app-specific authoring surface uses Maple
Button, Select and numeric Input atoms and the surface, text, primary, border and warning tokens.
It is available when `/pano/config` advertises `seamConstraintsSupported` and the preview supplies
positive dimensions plus `frames: [{assetId, path}]` in sorted absolute input-path order.

- Source selection follows that exact order; displayed frame numbers start at one, while submitted
  frame indices start at zero. Include and Exclude modes describe which frame must supply, or must
  not supply, pixels in a region.
- Pointer drag creates a bounded whole-pixel rectangle, rounding starts down and ends up. Labeled
  X, Y, Width and Height numeric inputs plus Add region (also Enter in a text field) provide the
  equivalent keyboard/nonpointer workflow. Enter on a numeric stepper only steps its value.
  The numbered region list names the mode, frame and coordinates;
  each region can be removed, and Clear regions removes all. Color is never the only identifier.
- Authoring always shows the full pre-crop preview canvas, including when Auto Crop is enabled.
  A version-1 `seamConstraints` request carries that preview's dimensions and regions at the
  request top level, separate from geometry options. Core maps this reference canvas to the final
  Boundary-Warp canvas. Explicit Preview regions and Create panorama preserve the original
  reference dimensions; drawing alone never requests another preview. Alignment remains reusable.
- Geometry or selected-input changes clear regions. Pending or stale previews disable authoring.
  Enqueuing a replacement preview immediately stops older polling and image downloads, before
  the debounce expires. A failed constrained preview leaves the last valid geometry available
  for correcting regions and retrying; a failed geometry replacement does not revive stale geometry.
  Tile disables authoring with an actionable Rotation/Auto message; Auto may itself refuse a
  tile mosaic. Constraints select graph-cut on the server. Unsupported binaries show an upgrade
  requirement rather than an authoring control.

## 6. Pages

A template plus organisms. Windows: `MapleUI/Pages/MuiPage*.cs`, each paired with a pure `Mui*PageReducer.cs` that holds the page's state transitions so they can be unit-tested.

| Page          | Web | Apple | Windows |
| ------------- | :-: | :---: | :-----: |
| Admin         |  —  |   —   |    ✓    |
| Board         |  —  |   —   |    ✓    |
| Browse        |  —  |   —   |    ✓    |
| Chat          |  —  |   —   |    ✓    |
| Document      |  —  |   —   |    ✓    |
| Editor        |  —  |   —   |    ✓    |
| Notifications |  —  |   —   |    ✓    |
| Pairing       |  —  |   —   |    ✓    |
| Preview       |  —  |   —   |    ✓    |
| Search        |  —  |   —   |    ✓    |
| Settings      |  —  |   —   |    ✓    |
| TV Map        |  —  |   —   |    ✓    |
| TV Timeline   |  —  |   —   |    ✓    |
| TV Viewer     |  —  |   —   |    ✓    |

14 page types, complete on Windows; none on Web or Apple.

---

## Totals

Each number is the count of ticks in that tier's table above.

| Tier         |    Web |  Apple | Windows |
| ------------ | -----: | -----: | ------: |
| Atoms        |     22 |     22 |      22 |
| Molecules L1 |     30 |     31 |      42 |
| Molecules L2 |      6 |      7 |      24 |
| Organisms    |      8 |      8 |      56 |
| Templates    |      2 |      1 |       7 |
| Pages        |      0 |      0 |      14 |
| **Total**    | **68** | **69** | **165** |

## Using the catalog

New product UI composes these components rather than hand-rolling markup. On web that is enforced: `src/web/scripts/check-maple-ui-adoption.mjs` freezes already-migrated directories and files, so a raw `<button>` or a `btn-primary`-style class re-entering one fails `bun run maple-ui:adoption-check` in `.github/workflows/web.yml`. Apple and Windows have no equivalent ratchet — the discipline there is review.

Apple consumers import the `MapleUI` package, which is deliberately dependency-free (no MapleCore, no third-party SPM packages) so sibling apps can consume it directly. It targets macOS 14 and iOS 17; the tvOS and watchOS apps do not link it.

What to specify when adding or changing an element:

- **Atoms** — every variant × size × state as a matrix, token references only, minimum hit area, focus-ring treatment. Then write the contract doc; the CI job requires all six sections.
- **Molecules** — internal spacing, overflow behaviour, which atom variants are permitted inside (a Banner uses ghost Buttons, not primary), empty and loading appearance.
- **Organisms** — layout per breakpoint, the loading/empty/error/partial data states, scroll and virtualization, keyboard traversal order.
- **Templates** — region min/max sizes, collapse and reflow order, overlay stacking.
- **Pages** — which organisms occupy which regions, and what changes per breakpoint.

See [best-practices](best-practices.md) for the Angular component rules and the Tailwind conversion recipe these components follow.
