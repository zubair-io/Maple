#!/usr/bin/env bash
# Creates a lean git worktree: optional sparse checkout, fixtures linked from
# one shared folder, and a check that Rust builds go through sccache.
# Usage and rationale: docs/worktrees.md. Windows twin: tools/new-worktree.ps1.
set -euo pipefail

usage() {
	cat <<'EOF'
Usage: tools/new-worktree.sh <branch> [options]

  --path DIR       Where to create the worktree
                   (default: <main checkout>-worktrees/<branch with / as ->)
  --base REF       Start point for a new branch (default: origin/main, fetched first)
  --only PATHS     Check out only these paths (comma-separated or repeated).
                   Top-level files and tools/
                   always come along. Omit for a full checkout.
  --fixtures DIR   Folder holding the large, gitignored test fixtures
                   (default: $MAPLE_FIXTURES_DIR, else the main checkout's test-fixtures/)
  -h, --help       Show this help
EOF
}

die() {
	echo "new-worktree: $*" >&2
	exit 1
}

branch=""
path=""
base="origin/main"
fixtures="${MAPLE_FIXTURES_DIR:-}"
only=()

while [ $# -gt 0 ]; do
	case "$1" in
	--path)
		path="${2:?--path needs a value}"
		shift 2
		;;
	--base)
		base="${2:?--base needs a value}"
		shift 2
		;;
	--only)
		IFS=, read -ra only_parts <<<"${2:?--only needs a value}"
		only+=("${only_parts[@]}")
		shift 2
		;;
	--fixtures)
		fixtures="${2:?--fixtures needs a value}"
		shift 2
		;;
	-h | --help)
		usage
		exit 0
		;;
	-*) die "unknown option $1 (see --help)" ;;
	*)
		[ -z "$branch" ] || die "only one branch name, got '$branch' and '$1'"
		branch="$1"
		shift
		;;
	esac
done

[ -n "$branch" ] || {
	usage >&2
	exit 1
}

main_checkout="$(git worktree list --porcelain | sed -n '1s/^worktree //p')"
[ -n "$main_checkout" ] || die "run this from inside a Maple checkout"

path="${path:-${main_checkout}-worktrees/${branch//\//-}}"
case "$path" in
/*) ;;
*) path="$PWD/$path" ;;
esac
fixtures="${fixtures:-$main_checkout/test-fixtures}"
[ ! -e "$path" ] || die "$path already exists"

checkout_flag=()
[ ${#only[@]} -eq 0 ] || checkout_flag=(--no-checkout)

if git -C "$main_checkout" show-ref --verify --quiet "refs/heads/$branch"; then
	git -C "$main_checkout" worktree add ${checkout_flag[@]+"${checkout_flag[@]}"} "$path" "$branch"
elif git -C "$main_checkout" ls-remote --exit-code origin "refs/heads/$branch" >/dev/null 2>&1; then
	git -C "$main_checkout" fetch origin "$branch"
	git -C "$main_checkout" worktree add ${checkout_flag[@]+"${checkout_flag[@]}"} --track -b "$branch" "$path" "origin/$branch"
else
	case "$base" in
	origin/*) git -C "$main_checkout" fetch origin "${base#origin/}" ;;
	esac
	git -C "$main_checkout" worktree add ${checkout_flag[@]+"${checkout_flag[@]}"} --no-track -b "$branch" "$path" "$base"
fi

if [ ${#only[@]} -gt 0 ]; then
	# tools/ is always included: the lefthook pre-commit and commit-msg hooks run scripts from it.
	git -C "$path" sparse-checkout set --cone tools "${only[@]}"
	git -C "$path" checkout --quiet
fi

linked=0
# Links each gitignored entry under $1 (relative to test-fixtures/) and recurses into
# directories git tracks, so a folder like references/ keeps its committed files.
link_fixtures() {
	local rel="$1" source name entry target
	mkdir -p "$path/test-fixtures/$rel"
	for source in "$fixtures/$rel"* "$fixtures/$rel".[!.]*; do
		[ -e "$source" ] || continue
		name="$(basename "$source")"
		entry="$rel$name"
		target="$path/test-fixtures/$entry"
		if git -C "$path" check-ignore --quiet "test-fixtures/$entry"; then
			[ ! -e "$target" ] && [ ! -L "$target" ] || continue
			ln -s "$source" "$target"
			linked=$((linked + 1))
		elif [ -d "$source" ] && [ ! -L "$source" ]; then
			link_fixtures "$entry/"
		fi
	done
}

if [ -d "$fixtures" ]; then
	fixtures="$(cd "$fixtures" && pwd -P)"
	link_fixtures ""
else
	echo "new-worktree: no fixtures folder at $fixtures, skipping links" >&2
fi

wrapper="${RUSTC_WRAPPER:-}"
if [ -z "$wrapper" ] && [ -f "${CARGO_HOME:-$HOME/.cargo}/config.toml" ]; then
	wrapper="$(sed -n 's/^[[:space:]]*rustc-wrapper[[:space:]]*=[[:space:]]*"\(.*\)".*/\1/p' \
		"${CARGO_HOME:-$HOME/.cargo}/config.toml" | head -n 1)"
fi

echo
echo "Worktree:  $path"
echo "Branch:    $branch"
if [ ${#only[@]} -gt 0 ]; then
	echo "Checkout:  sparse (tools ${only[*]}); widen with: git sparse-checkout add <path>"
else
	echo "Checkout:  full"
fi
echo "Fixtures:  $linked linked from $fixtures"
case "$wrapper" in
*sccache*) echo "Rust:      sccache ($wrapper) shares compiled crates across worktrees" ;;
*) echo "Rust:      WARNING sccache is not set up, so this worktree rebuilds every crate. See docs/worktrees.md" ;;
esac
