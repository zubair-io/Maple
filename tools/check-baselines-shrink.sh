#!/usr/bin/env bash
# The UI architecture baselines may only shrink: an entry that is not in the
# merge base's copy of a baseline fails.
#
# Usage: tools/check-baselines-shrink.sh <merge-base>
set -euo pipefail

merge_base="${1:?usage: tools/check-baselines-shrink.sh <merge-base>}"

# A duplicate pair is its two view names: `@path` only locates them, so a moved
# file is not a new entry. The Web components moved from maple-common to
# maple-ui (#6327): the same directory under its new project is not a new
# entry either.
entries() {
	grep -Ev '^(#|$)' |
		sed -E 's/@[^|]*//g' |
		sed -E 's#src/web/projects/maple-(common|ui)/src/lib/ui/#src/web/projects/maple-ui/src/lib/ui/#g' |
		sort -u || true
}

for baseline in tools/module-layers-baseline.txt tools/duplicate-components-baseline.txt tools/app-target-views-baseline.txt tools/web-boundary-baseline.txt; do
	if ! git cat-file -e "$merge_base:$baseline" 2>/dev/null; then
		continue
	fi
	added="$(comm -13 <(git show "$merge_base:$baseline" | entries) <(entries <"$baseline"))"
	if [ -n "$added" ]; then
		echo "FAIL: $baseline may only shrink; added:" >&2
		echo "$added" >&2
		exit 1
	fi
done
