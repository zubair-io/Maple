#!/usr/bin/env python3
"""Gate the Maple UI tiers and the UI/core boundary (#6299).

Rules, from docs/unified-component-catalog.md:
  layer       a component may use only components of its own tier or an earlier
              one (support < atoms < molecules L1 < molecules L2 < templates <
              organisms < pages < gallery). A Swift file takes its tier from
              its tier folder (Atoms, MoleculesL2, ...) and otherwise from its
              module (Sources/MapleUIMolecules, ...)
  ui-core     the design system imports nothing from the editor core
  core-ui     the editor core imports no UI framework and none of the app's
              own view modules (MapleTheme, MapleCanvasUI, MapleEditorUI,
              MapleLibraryUI, MapleDroneUI)
  ui-editor   the design system imports none of the app's own view modules
  editor-app  the app's view modules do not import the app
  view-layer  a view module imports only the view modules beneath it:
              MapleTheme < MapleCanvasUI < MapleEditorUI and MapleLibraryUI,
              and MapleLibraryUI < MapleDroneUI.
              The editor and the library do not import each other; what both
              show (the image canvas, the filmstrip bindings) is in
              MapleCanvasUI
  drone       of the view modules only MapleDroneUI imports MapleDJI
  shell       shared modules (MapleUI and the view modules) hold components, never an
              app shell or a navigation container: no NavigationStack,
              NavigationSplitView, NavigationView, TabView, WindowGroup,
              DocumentGroup or MenuBarExtra, no App or Scene conformance and
              no @main. Screens differ between apps because navigation does.
              The three files that host one today are named in
              SHELL_EXCEPTIONS with the reason
  core-layer  a core module imports only the core modules beneath it:
              MapleEditModel < MapleFormats < MapleRender, MapleFormats <
              MapleSources < one module per backend; MapleLibrary sits on
              MapleRender and every backend, since browsing opens sessions
              on any of them; the MapleCore umbrella re-exports them all
              and holds the agent bridge
  unclassified  a Web component directory has no tier: it is neither a row of
              the catalog nor the name of an Apple component

Known violations live in tools/module-layers-baseline.txt and may only shrink:
a violation that is not listed fails; a listed one that is gone is reported so
the line can be deleted.

Usage: tools/check_module_layers.py [--root DIR] [--update-baseline]
"""

from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path

SWIFT_UI = Path("src/apple/Packages/MapleUI/Sources")
SWIFT_CORE = Path("src/apple/Packages/MapleCore/Sources")
EDITOR_UI = Path("src/apple/Packages/MapleEditorUI/Sources")
WEB_UI = Path("src/web/projects/maple-ui/src/lib/ui")
BASELINE = Path("tools/module-layers-baseline.txt")

SUPPORT, ATOMS, MOLECULES, MOLECULES_L2, TEMPLATES, ORGANISMS, PAGES, GALLERY = range(8)

SWIFT_TIER_BY_MODULE = {
    "MapleUIAtoms": SUPPORT,
    "MapleUIMolecules": MOLECULES,
    "MapleUITemplates": TEMPLATES,
    "MapleUIOrganisms": ORGANISMS,
    "MapleUIPages": PAGES,
    "MapleUIGallery": GALLERY,
}
SWIFT_TIER_BY_FOLDER = {
    "Atoms": ATOMS,
    "Molecules": MOLECULES,
    "MoleculesL2": MOLECULES_L2,
    "Templates": TEMPLATES,
    "Organisms": ORGANISMS,
    "OrganismsB": ORGANISMS,
    "Pages": PAGES,
    "Gallery": GALLERY,
}
WEB_TIER_BY_DIRECTORY = {"internal": SUPPORT, "pages": PAGES}
CATALOG = Path("docs/unified-component-catalog.md")
TIER_BY_CATALOG_SECTION = {
    "Atoms": ATOMS,
    "Molecules — Level 1": MOLECULES,
    "Molecules — Level 2": MOLECULES_L2,
    "Templates": TEMPLATES,
    "Organisms": ORGANISMS,
}
CATALOG_SECTION = re.compile(r"^## (?:\d+\. )?(.+?)\s*$")
CATALOG_ROW = re.compile(r"^\| ([^|]*[A-Za-z0-9][^|]*?)\s*\|")

BELOW_FORMATS = frozenset({"MapleEditModel"})
BELOW_RENDER = BELOW_FORMATS | {"MapleFormats"}
BELOW_BACKEND = BELOW_RENDER | {"MapleSources"}
CORE_LAYERS = {
    "MapleImmichKit": frozenset(),
    "MapleEditModel": frozenset(),
    "MapleFormats": BELOW_FORMATS,
    "MapleRender": BELOW_RENDER,
    "MapleSources": BELOW_RENDER,
    "MapleSourceSMB": BELOW_BACKEND,
    "MapleSourcePhotos": BELOW_BACKEND,
    "MapleSourceImmich": BELOW_BACKEND | {"MapleImmichKit"},
    "MapleLibrary": BELOW_BACKEND
    | {
        "MapleRender",
        "MapleSourceSMB",
        "MapleSourcePhotos",
        "MapleSourceImmich",
        "MapleImmichKit",
    },
}
UMBRELLA = "MapleCore"
LAYERED_MODULES = frozenset(CORE_LAYERS) | {UMBRELLA}
CORE_MODULES = LAYERED_MODULES | {"RawPipeline", "MapleMCP", "MapleAgentWire"}
VIEW_LAYERS = {
    "MapleTheme": frozenset(),
    "MapleCanvasUI": frozenset({"MapleTheme"}),
    "MapleEditorUI": frozenset({"MapleTheme", "MapleCanvasUI"}),
    "MapleLibraryUI": frozenset({"MapleTheme", "MapleCanvasUI"}),
    "MapleDroneUI": frozenset({"MapleTheme", "MapleCanvasUI", "MapleLibraryUI"}),
}
EDITOR_UI_MODULES = frozenset(VIEW_LAYERS)
DRONE_ENGINE, DRONE_UI = "MapleDJI", "MapleDroneUI"
UI_FRAMEWORKS = {"SwiftUI", "MapleUI"} | EDITOR_UI_MODULES
APP_MODULE = "Maple"
SHELL_CONTAINERS = (
    "NavigationStack",
    "NavigationSplitView",
    "NavigationView",
    "TabView",
    "WindowGroup",
    "DocumentGroup",
    "MenuBarExtra",
)
SHELL_EXCEPTIONS = {
    "MapleUIGallery/MapleUIGalleryView.swift": "the specimen browser pages through its sections",
    "MapleEditorUI/PeoplePickerSheet.swift": "a sheet's own title bar and Done button",
    "MapleLibraryUI/AdjustmentGroupPickerSheet.swift": "a sheet's own title bar and its Cancel and Paste buttons",
    "MapleEditorUI/EditorWorkflowPanel.swift": "a sheet's own title bar and Done button",
    "MapleLibraryUI/BatchExportPanel.swift": "a sheet's own title bar and its Cancel and confirm buttons",
    "MapleLibraryUI/BatchMetadataSheet.swift": "a sheet's own title bar and its Cancel and confirm buttons",
    "MapleLibraryUI/BatchRenameSheet.swift": "a sheet's own title bar and its Cancel and confirm buttons",
    "MapleLibraryUI/PhoneAssetMovePicker.swift": "a sheet's own title bar and its Cancel and confirm buttons",
    "MapleLibraryUI/NativeExportRecipePanel.swift": "a sheet's own title bar and its Cancel and confirm buttons",
    "MapleLibraryUI/PanoMergeView.swift": "a sheet's own title bar and its Cancel and confirm buttons",
    "MapleLibraryUI/PanoSeamEditor.swift": "a sheet's own title bar and its Cancel and confirm buttons",
    "MapleLibraryUI/ExportPanel.swift": "a sheet's own title bar and its Cancel and confirm buttons",
}
SHELL_USE = re.compile(
    rf"\b({'|'.join(SHELL_CONTAINERS)})\b|(@main)\b"
    r"|\b(?:struct|class|enum|actor)\s+\w+\s*:[^{\n]*\b(App|Scene)\b"
)

SWIFT_DECLARATION = re.compile(
    r"^\s*(?:[a-z@(]\S*\s+)*(?:struct|class|enum|protocol|actor|typealias)\s+(Mui\w+)",
    re.MULTILINE,
)
SWIFT_REFERENCE = re.compile(r"\bMui[A-Z]\w*")
SWIFT_IMPORT = re.compile(
    r"^[ \t]*(?:@\w+[ \t]+)*import[ \t]+(?:(?:struct|class|enum|protocol|typealias|func|let|var)[ \t]+)?(\w+)",
    re.MULTILINE,
)
SWIFT_COMMENT = re.compile(r"//.*")
WEB_SIBLING_IMPORT = re.compile(r"""from\s+['"]\.\./([\w-]+)/""")


def kebab(name: str) -> str:
    spaced = re.sub(r"([a-z])([A-Z0-9])", r"\1-\2", name)
    return re.sub(r"([A-Z]+)([A-Z][a-z])", r"\1-\2", spaced).lower()


def swift_tier(path: Path, ui_root: Path) -> int:
    module, *folders = path.relative_to(ui_root).parts[:-1]
    module_tier = SWIFT_TIER_BY_MODULE.get(module, SUPPORT)
    return SWIFT_TIER_BY_FOLDER.get(folders[0], module_tier) if folders else module_tier


def swift_sources(directory: Path) -> list[Path]:
    return sorted(directory.rglob("*.swift")) if directory.is_dir() else []


def read_swift(path: Path) -> str:
    return SWIFT_COMMENT.sub("", path.read_text(encoding="utf-8"))


def forbidden_core_imports(module: str, imports: set[str]) -> set[str]:
    if module == UMBRELLA:
        return set()
    return (imports & LAYERED_MODULES) - CORE_LAYERS.get(module, frozenset()) - {module}


def swift_violations(root: Path) -> tuple[set[str], dict[str, int]]:
    ui_root = root / SWIFT_UI
    sources = {path: read_swift(path) for path in swift_sources(ui_root)}
    tier_of_type: dict[str, int] = {}
    for path, text in sources.items():
        tier = swift_tier(path, ui_root)
        for name in SWIFT_DECLARATION.findall(text):
            tier_of_type[name] = min(tier, tier_of_type.get(name, tier))

    violations = set()
    for path, text in sources.items():
        relative = path.relative_to(root).as_posix()
        tier = swift_tier(path, ui_root)
        violations |= {
            f"layer|{relative}|{name}"
            for name in set(SWIFT_REFERENCE.findall(text))
            if tier_of_type.get(name, SUPPORT) > tier
        }
        imports = set(SWIFT_IMPORT.findall(text))
        violations |= {
            f"ui-core|{relative}|{module}" for module in imports & CORE_MODULES
        }
        violations |= {
            f"ui-editor|{relative}|{module}" for module in imports & EDITOR_UI_MODULES
        }

    core_root = root / SWIFT_CORE
    for path in swift_sources(core_root):
        relative = path.relative_to(root).as_posix()
        imports = set(SWIFT_IMPORT.findall(read_swift(path)))
        violations |= {
            f"core-ui|{relative}|{module}" for module in imports & UI_FRAMEWORKS
        }
        violations |= {
            f"core-layer|{relative}|{module}"
            for module in forbidden_core_imports(
                path.relative_to(core_root).parts[0], imports
            )
        }

    violations |= {
        f"editor-app|{path.relative_to(root).as_posix()}|{APP_MODULE}"
        for path in swift_sources(root / EDITOR_UI)
        if APP_MODULE in SWIFT_IMPORT.findall(read_swift(path))
    }

    for path in swift_sources(root / EDITOR_UI):
        module = path.relative_to(root / EDITOR_UI).parts[0]
        imports = set(SWIFT_IMPORT.findall(read_swift(path)))
        violations |= {
            f"view-layer|{path.relative_to(root).as_posix()}|{imported}"
            for imported in (imports & EDITOR_UI_MODULES)
            - VIEW_LAYERS.get(module, frozenset())
            - {module}
        }
        if DRONE_ENGINE in imports and module != DRONE_UI:
            violations.add(
                f"drone|{path.relative_to(root).as_posix()}|{DRONE_ENGINE}"
            )

    for directory in (ui_root, root / EDITOR_UI):
        for path in swift_sources(directory):
            if path.relative_to(directory).as_posix() in SHELL_EXCEPTIONS:
                continue
            relative = path.relative_to(root).as_posix()
            violations |= {
                f"shell|{relative}|{next(filter(None, match))}"
                for match in SHELL_USE.findall(read_swift(path))
            }

    tier_of_component = {
        kebab(path.stem.removeprefix("Mui")): swift_tier(path, ui_root)
        for path in sources
        if path.stem.startswith("Mui") and "+" not in path.stem
    }
    return violations, tier_of_component


def catalog_tiers(root: Path) -> dict[str, int]:
    catalog = root / CATALOG
    if not catalog.is_file():
        return {}
    tiers: dict[str, int] = {}
    tier = None
    for line in catalog.read_text(encoding="utf-8").splitlines():
        section = CATALOG_SECTION.match(line)
        if section:
            tier = TIER_BY_CATALOG_SECTION.get(section.group(1))
            continue
        row = CATALOG_ROW.match(line)
        if tier is not None and row and row.group(1) != "Component":
            tiers[re.sub(r"[^a-z0-9]+", "-", row.group(1).lower()).strip("-")] = tier
    return tiers


def web_violations(root: Path, tier_of_component: dict[str, int]) -> set[str]:
    ui_root = root / WEB_UI
    if not ui_root.is_dir():
        return set()
    tiers = {**tier_of_component, **catalog_tiers(root), **WEB_TIER_BY_DIRECTORY}
    violations = set()
    for directory in sorted(path for path in ui_root.iterdir() if path.is_dir()):
        relative_directory = directory.relative_to(root).as_posix()
        if directory.name not in tiers:
            violations.add(f"unclassified|{relative_directory}|")
            continue
        tier = tiers[directory.name]
        for path in sorted(directory.rglob("*.ts")):
            if path.name.endswith(".spec.ts"):
                continue
            relative = path.relative_to(root).as_posix()
            violations |= {
                f"layer|{relative}|{sibling}"
                for sibling in set(
                    WEB_SIBLING_IMPORT.findall(path.read_text(encoding="utf-8"))
                )
                if tiers.get(sibling, SUPPORT) > tier
            }
    return violations


def collect(root: Path) -> set[str]:
    swift, tier_of_component = swift_violations(root)
    return swift | web_violations(root, tier_of_component)


def read_baseline(path: Path) -> set[str]:
    if not path.is_file():
        return set()
    lines = (line.strip() for line in path.read_text(encoding="utf-8").splitlines())
    return {line for line in lines if line and not line.startswith("#")}


def write_baseline(path: Path, violations: set[str]) -> None:
    header = (
        "# Known tier and UI/core boundary violations (tools/check_module_layers.py).\n"
        "# This list may only shrink. Format: rule|file|symbol-or-module.\n"
    )
    path.write_text(
        header + "".join(f"{line}\n" for line in sorted(violations)), encoding="utf-8"
    )


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument(
        "--root", type=Path, default=Path(__file__).resolve().parent.parent
    )
    parser.add_argument("--update-baseline", action="store_true")
    arguments = parser.parse_args(argv)

    root = arguments.root.resolve()
    baseline_path = root / BASELINE
    violations = collect(root)

    if arguments.update_baseline:
        write_baseline(baseline_path, violations)
        print(f"OK: wrote {len(violations)} known violation(s) to {BASELINE}")
        return 0

    baseline = read_baseline(baseline_path)
    new = sorted(violations - baseline)
    fixed = sorted(baseline - violations)
    for line in fixed:
        print(f"NOTE: no longer violated, delete from {BASELINE}: {line}")
    for line in new:
        print(f"FAIL: {line}", file=sys.stderr)
    if new:
        print(
            f"FAIL: {len(new)} new violation(s). A component may use only its own tier or an "
            "earlier one, MapleUI may not import the core, the core may not import a UI "
            "framework or the app's view modules, a core module may import only the core modules "
            "beneath it, the app's view modules may not import the app, and shared modules hold "
            "no app shell or navigation container. See "
            "docs/unified-component-catalog.md and docs/apple.md.",
            file=sys.stderr,
        )
        return 1
    print(f"OK: no new violations ({len(violations)} known, {len(fixed)} fixed)")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
