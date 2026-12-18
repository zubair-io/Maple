#!/usr/bin/env bash
# Captures each browse screen from a Debug Maple.app on this Mac.
#
#   capture-mac.sh <Maple.app> <work dir> <run label> [screen id]
#
# Makes an unsandboxed copy of the app under its own identifier
# (audit-copy.sh), stages the fixture library, launches the copy in the
# background once per screen with MAPLE_DESIGN_AUDIT naming the
# screen's state (see AppShell+DesignAudit.swift), waits for the app to say
# the state is drawn, and captures the window with `screencapture -l`, which
# works while the window sits behind others. The window is 1512 × 982 points,
# the design's desktop size.
set -euo pipefail

APP=$1
WORK=$2
RUN=$3
ONLY=${4:-}
HERE=$(cd "$(dirname "$0")" && pwd)
FIXTURE="$WORK/library"
READY="$WORK/ready"
OUT="$WORK/app/$RUN/mac"
mkdir -p "$OUT"
APP=$(bash "$HERE/audit-copy.sh" "$APP" "$WORK/bin" | tail -1)
defaults delete app.justmaple.designaudit >/dev/null 2>&1 || true

python3 "$HERE/make-fixture.py" "$WORK/proto" "$WORK/design/fixture.json" "$FIXTURE" >/dev/null

swiftc -O -o "$WORK/window-id" "$HERE/window-id.swift" 2>/dev/null || true

python3 - "$HERE/screens.json" "$ONLY" >"$WORK/mac-screens.tsv" <<'PY'
import json, sys
spec = json.load(open(sys.argv[1]))
for s in spec["screens"]:
    if "desktop" in s["forms"] and (not sys.argv[2] or s["id"] == sys.argv[2]):
        print(s["id"] + "\t" + json.dumps(s["app"]))
PY

while IFS=$'\t' read -r id state; do
	rm -f "$READY"
	pkill -f "$APP/Contents/MacOS/" 2>/dev/null || true
	sleep 1
	MAPLE_DESIGN_AUDIT="$state" MAPLE_DESIGN_AUDIT_ROOT="$FIXTURE" \
		open -g -n -F "$APP" --env MAPLE_DESIGN_AUDIT="$state" --env MAPLE_DESIGN_AUDIT_ROOT="$FIXTURE"
	for _ in $(seq 1 60); do
		[[ -f "$READY" ]] && break
		sleep 0.5
	done
	[[ -f "$READY" ]] || echo "warning: $id never reported ready; capturing anyway" >&2
	sleep 1.5
	pid=$(pgrep -nf "$APP/Contents/MacOS/")
	wid=$("$WORK/window-id" "$pid")
	screencapture -x -o -l "$wid" "$OUT/$id.png"
	echo "$id -> $OUT/$id.png"
done <"$WORK/mac-screens.tsv"
pkill -f "$APP/Contents/MacOS/" 2>/dev/null || true
