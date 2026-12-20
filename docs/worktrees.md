# Lean worktrees

`tools/new-worktree.sh` (macOS and Linux) and `tools/new-worktree.ps1` (Windows) create a git worktree that holds only what a change needs. Several agents or branches can then work side by side without each one copying the repository, the test photos or the Rust build.

## What a worktree costs

| Part                                     | Without the script                            | With the script                                    |
| ---------------------------------------- | --------------------------------------------- | -------------------------------------------------- |
| Git history (`.git`)                     | Shared already: every worktree uses one store | Same                                               |
| Checked-out files (about 650 MB)         | A full copy per worktree                      | Only the paths you name with `--only` (10–20 MB)   |
| Test fixtures (`test-fixtures/raws` etc) | Missing, or copied in by hand (6.5 GB)        | Linked to one shared folder, never copied          |
| Rust build (`src/raw-pipeline/target`)   | 20–27 GB and a 5–25 minute build per worktree | Still per worktree, but sccache serves most crates |

## Create a worktree

Run it from any Maple checkout. With no options you get a full checkout on a new branch from a freshly fetched `origin/main`, next to the main checkout in `<checkout>-worktrees/<branch>`.

```bash
# macOS / Linux
tools/new-worktree.sh fix/grid-scroll
tools/new-worktree.sh fix/grid-scroll --only src/desktop,src/raw-pipeline
```

```powershell
# Windows (PowerShell 5.1 or 7)
tools\new-worktree.ps1 fix/grid-scroll
tools\new-worktree.ps1 fix/grid-scroll -Only src/desktop,src/raw-pipeline
```

| Option (sh / ps1)          | Does                                                                                                     |
| -------------------------- | -------------------------------------------------------------------------------------------------------- |
| `--only` / `-Only`         | Sparse checkout of just these folders (comma-separated). Top-level files and `tools/` always come along. |
| `--path` / `-Path`         | Put the worktree somewhere else.                                                                         |
| `--base` / `-Base`         | Start a new branch from another ref (default `origin/main`).                                             |
| `--fixtures` / `-Fixtures` | The shared fixtures folder. Default: `$MAPLE_FIXTURES_DIR`, else the main checkout's `test-fixtures/`.   |

If the branch already exists locally or on `origin`, the script checks it out instead of creating it.

## Sparse checkouts

`--only` must name everything the build reads, not just the files you edit. Rough guide:

| Work on                 | Pass                           |
| ----------------------- | ------------------------------ |
| Rust core or CLI        | `src/raw-pipeline`             |
| Windows / desktop shell | `src/desktop,src/raw-pipeline` |
| Web editor              | `src/web,src/raw-pipeline`     |
| Apple app               | `src/apple,src/raw-pipeline`   |
| Docs only               | `docs`                         |

Need more later? `git sparse-checkout add <path>` inside the worktree. `git sparse-checkout disable` turns it back into a full checkout. Git still sees the whole tree, so commits, diffs and rebases work as usual.

The pre-commit hooks that scan `src/apple` and `src/web` (module layers, duplicate components) only see the folders you checked out. CI runs them over the full tree, so treat CI as the gate for those.

## Test fixtures

Only gitignored entries of the fixtures folder (`raws/`, the reference images under `references/`, and the like) are linked. Committed fixtures such as `budgets.json` and `references/film/` stay real files that git tracks: the script walks into a folder that git partly tracks and links only its ignored children. On macOS and Linux the links are symlinks. On Windows, folders are linked as junctions and files as hard links, so neither admin rights nor Developer Mode is needed.

Keep the big files in one place. Either leave them in the main checkout's `test-fixtures/` or move them to a folder outside the repo and set `MAPLE_FIXTURES_DIR` to it.

## Rust builds: sccache, not a shared target folder

Do not point every worktree at one `CARGO_TARGET_DIR`. Concurrent builds then wait on cargo's lock and keep invalidating each other's fingerprints, which is slower than separate folders. Each worktree keeps its own `target/`, and `sccache` shares the compiled crates between them. Set it up once per machine as described in `CLAUDE.md` § "Shared Rust builds (sccache)". The script warns when it can't find sccache in `RUSTC_WRAPPER` or `~/.cargo/config.toml`.

Web dependencies are not shared either: run `bun install` in the worktree. Bun installs from its global cache, so this is quick.

## Remove a worktree

```bash
git worktree remove ../Maple-worktrees/fix-grid-scroll    # macOS / Linux
```

```powershell
tools\new-worktree.ps1 -Remove ..\Maple-worktrees\fix-grid-scroll    # Windows
```

On macOS and Linux, `git worktree remove` deletes the links and leaves the shared fixtures alone. On Windows, use `-Remove`: it unlinks the fixture junctions first so nothing can follow them into the shared folder, then runs `git worktree remove`. Delete the branch with `git branch -D <branch>` once it has merged.
