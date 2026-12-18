"""Conservative heavy-CI selector; uncertainty always selects every consumer."""

import json
import os
import re
import subprocess
from functools import cache
from pathlib import Path

BUILD_CONSUMERS = ("android", "windows", "web", "maple", "codegen", "swift")
CONSUMERS = (*BUILD_CONSUMERS, "release", "ci")
BUILDS = frozenset(BUILD_CONSUMERS)
ALL = frozenset(CONSUMERS)
CODEGEN_DOCS = frozenset(
    f"docs/{name}.{extension}"
    for name in ("capability-registry", "camera-support")
    for extension in ("md", "json")
)
ROOT = Path(__file__).resolve().parent.parent
# The jobs on the Mac runners read src/scripts only through these trees.
SWIFT_SCRIPT_READERS = ("src/apple", ".github/workflows/apple.yml")
SCRIPT_TREE = "src/scripts"


def script_names(files):
    """Files of the tree by the names other files use for them."""
    rel = {file: file.removeprefix(f"{SCRIPT_TREE}/") for file in files}
    return {file: (name, name.rsplit("/", 1)[-1]) for file, name in rel.items()}


def script_mentions(repo, names, paths):
    """Tracked files of src/scripts that the text of `paths` names or imports."""
    patterns = {
        name
        for file, pair in names.items()
        if not file.endswith(".md")
        for name in pair
    }
    stems = [
        pair[1][:-3]
        for file, pair in names.items()
        if file.endswith(".py") and re.fullmatch(r"\w+", pair[1][:-3])
    ]
    named = subprocess.run(
        ["git", "grep", "-hIoF", "-f", "-", "--", *paths],
        cwd=repo,
        input="\n".join(sorted(patterns)).encode(),
        capture_output=True,
        timeout=120,
    )
    import_form = f"(^|[ \t;])(from|import|-m)[ \t]+({'|'.join(stems)})"
    imported = subprocess.run(
        ["git", "grep", "-hIoE", import_form, "--", *paths],
        cwd=repo,
        capture_output=True,
        timeout=120,
    )
    if named.returncode > 1 or imported.returncode > 1:
        raise subprocess.SubprocessError("git grep failed")
    tokens = set(named.stdout.decode().split("\n")) | {
        f"{line.split()[-1]}.py" for line in imported.stdout.decode().splitlines()
    }
    return {file for file, pair in names.items() if tokens & set(pair)}


@cache
def swift_script_closure(root=ROOT):
    """Scripts the Mac jobs can run: named by their trees, then by those scripts."""
    try:
        listing = git(root, "ls-files", "-z", "--", SCRIPT_TREE)
        names = script_names(os.fsdecode(listing).split("\0")[:-1])
        # git grep finds nothing, without failing, in a path that was renamed away.
        missing = [
            reader
            for reader in SWIFT_SCRIPT_READERS
            if not git(root, "ls-files", "--", reader).strip()
        ]
        if missing or not names:
            return frozenset(), False
        reached = frozenset(script_mentions(root, names, SWIFT_SCRIPT_READERS))
        while True:
            more = (
                script_mentions(root, names, sorted(reached)) | reached
                if reached
                else reached
            )
            if more == reached:
                return reached, True
            reached = frozenset(more)
    except (OSError, subprocess.SubprocessError):
        return frozenset(), False


SWIFT_WEB_INPUTS = frozenset(
    (
        "src/web/package.json",
        "src/web/bun.lock",
        "src/web/playwright.recipe-interchange.config.ts",
        "src/web/projects/maple-editor/src/lib/export/export-recipe-store.ts",
        "src/web/projects/maple-editor/src/lib/generated/export-recipe.generated.ts",
    )
)
SWIFT_DOCS = frozenset(("docs/design/maple-ui/apple-icon-inventory.json",))
SWIFT_REGRESSION_LISTS = frozenset(
    (
        ".github/swift-regressions/run.txt",
        ".github/swift-regressions/excluded.txt",
    )
)
# A sidecar contract record selects only its owning suite and codegen, which
# derives the capability registry from it; registry changes land in generated
# files that select their own platforms.
SIDECAR_CONTRACT_RECORDS = {
    "test-fixtures/qualification/sidecar_contract_apple.json": frozenset(
        ("swift", "codegen")
    ),
}
# Run only by the owning platform's jobs, unlike the shared scripts trees.
PLATFORM_OWNED_SCRIPT_PREFIXES = ("src/android/", "src/windows/scripts/")
# A workflow edit selects the consumers whose jobs it defines, plus `ci`, which
# runs the tests that parse every workflow file.
WORKFLOW_CONSUMERS = {
    ".github/workflows/android.yml": {"android", "ci"},
    # version-sync.yml calls it to validate a release.
    ".github/workflows/apple.yml": {"swift", "ci", "release"},
    ".github/workflows/cross.yml": {"ci", "codegen", "release", "web"},
    ".github/workflows/maple-types.yml": {"maple", "ci"},
    ".github/workflows/web.yml": {"web", "ci"},
    ".github/workflows/windows.yml": {"windows", "ci"},
    # Not gated on the selector: each runs on its own path filter or event.
    **{
        f".github/workflows/{name}.yml": {"ci"}
        for name in (
            "android-distribution",
            "cloudflare",
            "core-freshness",
            "deploy-drive-connect",
            "deploy-hosted",
            "desktop",
            "linux",
            "muse-pr-review",
            "raw-pipeline",
        )
    },
}
METADATA = frozenset(
    name + extension
    for name in ("README", "AGENTS", "CLAUDE", "LICENSE")
    for extension in ("", ".md", ".txt")
)


def selection(consumers, reason):
    return {name: name in consumers for name in CONSUMERS}, reason


def dependencies(path):
    parts = path.split("/")
    if not path or any(part in ("", ".", "..") for part in parts):
        return ALL
    if path.startswith(("tools/release_", "tools/test_release_")) or path in (
        "tools/sync-release-version.sh",
        ".github/workflows/version-sync.yml",
        ".github/workflows/release-handoff.yml",
    ):
        return {"release"}
    if path in ("tools/generate_nlm_exp_table.py", "tools/test_nlm_exp_table.py"):
        return {"codegen"}
    # core-freshness.yml and its script gate pull requests themselves.
    if path in ("tools/core_freshness.py", "tools/test_ci_core_freshness.py"):
        return {"ci"}
    # Linux and Windows jobs install nasm with it; apple.yml does not (test_ci_script_and_workflow_selection.py).
    if path in ("tools/install-nasm.sh", "tools/test_ci_install_nasm.py"):
        return ALL - {"swift"}
    # linux.yml and cloudflare.yml filter on these trees; no selected suite builds them.
    if path.startswith(("src/linux/", "src/cloudflare/")):
        return frozenset()
    # The local design audit (docs/testing.md) runs on a developer's Mac; no workflow reads it.
    if path.startswith("tools/design-audit/"):
        return frozenset()
    if path in WORKFLOW_CONSUMERS:
        return WORKFLOW_CONSUMERS[path]
    if path.startswith(f"{SCRIPT_TREE}/"):
        closure, complete = swift_script_closure()
        # A deleted script is in no closure, yet a Mac job may still call it.
        gone = not (ROOT / path).is_file()
        # Only the Mac jobs are narrowed: every other consumer may read any script.
        return ALL if gone or not complete or path in closure else ALL - {"swift"}
    owner_run = path.startswith(PLATFORM_OWNED_SCRIPT_PREFIXES)
    if path.startswith((".github/workflows/", ".github/actions/")) or (
        not owner_run
        and any(part in ("scripts", "ci_scripts") for part in parts[:-1])
    ):
        return ALL
    if path in SIDECAR_CONTRACT_RECORDS:
        return SIDECAR_CONTRACT_RECORDS[path]
    if path.startswith(("src/raw-pipeline/", "test-fixtures/", "tools/qualification/")):
        return BUILDS
    if path.startswith("src/apple/MapleUITests/Goldens/.calibration/"):
        return BUILDS
    # Android stages the shared layout raster and exports MapleUI's bundled
    # fonts/glyphs. Ordinary Swift changes are still codegen-only.
    if path.startswith(
        (
            "src/apple/MapleUITests/Fixtures/",
            "src/apple/Packages/MapleUI/Sources/MapleUIAtoms/Resources/",
        )
    ):
        return {"android", "codegen", "swift"}
    if path == (
        "src/apple/Packages/MapleCore/Sources/MapleRender/Resources/builtin-presets.json"
    ):
        return {"maple", "web", "codegen", "swift", "android"}
    if path.startswith(
        (
            "src/apple/Maple/Assets.xcassets/AppIcon.appiconset/",
            "src/apple/Maple/Assets.xcassets/LaunchLogo.imageset/",
        )
    ):
        return {"android", "web", "codegen", "swift"}
    if path.startswith("docs/design/maple-ui/components/"):
        return {"web"}
    if path in SWIFT_DOCS or path in SWIFT_REGRESSION_LISTS:
        return {"swift"}
    generated = "generated" in path.lower().split("/") or path.endswith(
        (".generated.ts", ".g.cs")
    )
    codegen = (
        {"codegen"}
        if generated
        or path
        in (
            "src/android/native/src/fields.rs",
            "src/android/native/src/canvas_zoom_abi.rs",
            "src/android/app/src/main/res/values/maple-tokens.xml",
        )
        else set()
    )
    swift = (
        {"swift"}
        if path in SWIFT_WEB_INPUTS
        or path.startswith("src/web/e2e/recipe-interchange/")
        else set()
    )
    if path.startswith("src/android/"):
        return {"android"} | codegen
    # Android takes its version from the package manifest.
    if path == "src/maple/package.json":
        return {"android", "maple", "web"}
    # The web workflow fixture server calls the native library through src/maple.
    if path.startswith("src/maple/"):
        return {"maple", "web"} | codegen | swift
    if path.startswith("src/web/"):
        android = (
            {"android"}
            if path.startswith(
                (
                    "src/web/projects/maple-ui/src/lib/icons/",
                    "src/web/projects/maple-editor/src/lib/maple-cache/",
                )
            )
            else set()
        )
        return {"web"} | codegen | android | swift
    if path.startswith("src/windows/"):
        return (
            {"windows"}
            | codegen
            | (
                {"codegen"}
                if path == "src/windows/Maple.WinUI/Themes/Tokens.xaml"
                else set()
            )
        )
    if path.startswith("src/apple/"):
        return {"codegen", "swift"}
    if path in CODEGEN_DOCS:
        return {"codegen"}
    if path.startswith("docs/") or path in METADATA:
        return frozenset()
    return ALL


def classify_paths(paths):
    if not paths:
        return selection(ALL, "Empty diff; conservatively running all consumers.")
    consumers = frozenset().union(*(dependencies(path) for path in paths))
    return selection(
        consumers,
        f"Classified {len(paths)} changed paths using conservative dependency rules "
        "(unknown paths select all consumers).",
    )


def valid_sha(value):
    if (
        not isinstance(value, str)
        or not re.fullmatch(r"(?:[0-9a-fA-F]{40}|[0-9a-fA-F]{64})", value)
        or set(value) == {"0"}
    ):
        raise ValueError("Missing, zero, or invalid commit SHA")
    return value


def git(repo, *args):
    return subprocess.run(
        ["git", *args], cwd=repo, check=True, capture_output=True, timeout=60
    ).stdout


def select(event_name, event, repo="."):
    if event_name not in ("pull_request", "push", "merge_group"):
        return selection(
            ALL, "Manual, reusable, or unknown event; running all consumers."
        )
    try:
        if event_name == "pull_request":
            pr = event["pull_request"]
            head_ref = pr["head"]["ref"]
            if not isinstance(head_ref, str) or not head_ref:
                raise ValueError("Missing PR head ref")
            if head_ref.startswith("release/next-v"):
                return selection(ALL, "Release PR override; running all consumers.")
            base, head = valid_sha(pr["base"]["sha"]), valid_sha(pr["head"]["sha"])
        elif event_name == "merge_group":
            group = event["merge_group"]
            base, head = valid_sha(group["base_sha"]), valid_sha(group["head_sha"])
        else:
            base, head = valid_sha(event["before"]), valid_sha(event["after"])
        for sha in (base, head):
            if git(repo, "cat-file", "-t", sha).strip() != b"commit":
                raise ValueError("Event SHA is not a commit")
        if event_name == "merge_group":
            git(repo, "merge-base", "--is-ancestor", base, head)
            # base_sha can be an earlier synthetic queue commit. A later group
            # must still run consumers changed by every PR ahead of it.
            return selection(ALL, "Merge group; running all consumers on combined head.")
        start = (
            valid_sha(git(repo, "merge-base", "--all", base, head).decode().strip())
            if event_name == "pull_request"
            else base
        )
        raw = git(repo, "diff", "--name-only", "-z", "--no-renames", start, head, "--")
        if raw and (not raw.endswith(b"\0") or b"\0\0" in raw):
            raise ValueError("Invalid NUL-delimited diff")
        paths = [os.fsdecode(path) for path in raw.split(b"\0")[:-1]]
        outputs, reason = classify_paths(paths)
        return outputs, f"{event_name}: {start}..{head}. {reason}"
    except (KeyError, TypeError, ValueError, OSError, subprocess.SubprocessError):
        return selection(
            ALL, "Diff unavailable or invalid event refs/data; running all consumers."
        )


def main():
    event_name = os.environ.get("GITHUB_EVENT_NAME", "")
    try:
        event = json.loads(Path(os.environ["GITHUB_EVENT_PATH"]).read_text())
    except (KeyError, OSError, ValueError):
        outputs, reason = selection(
            ALL, "Event payload unavailable or invalid; running all consumers."
        )
    else:
        outputs, reason = select(event_name, event)
    output = "".join(
        f"{name}={str(value).lower()}\n" for name, value in outputs.items()
    )
    print(output, end="")
    if os.environ.get("GITHUB_OUTPUT"):
        with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as stream:
            stream.write(output)
    if os.environ.get("GITHUB_STEP_SUMMARY"):
        with open(os.environ["GITHUB_STEP_SUMMARY"], "a", encoding="utf-8") as stream:
            stream.write(
                f"### CI dependency selector\n\n{reason}\n\n```text\n{output}```\n"
            )


if __name__ == "__main__":
    main()
