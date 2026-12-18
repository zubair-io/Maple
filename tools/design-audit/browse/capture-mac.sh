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
mkdir -p "$WORK"
WORK=$(cd "$WORK" && pwd)
FIXTURE="$WORK/library"
READY="$WORK/ready"
OUT="$WORK/app/$RUN/mac"
mkdir -p "$OUT"
APP=$(bash "$HERE/audit-copy.sh" "$APP" "$WORK/bin" | tail -1)

python3 "$HERE/make-fixture.py" "$WORK/proto" "$WORK/design/fixture.json" "$FIXTURE" >/dev/null

swiftc -O -o "$WORK/window-id" "$HERE/window-id.swift"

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
	# Each screen starts from empty preferences, so recents never depend on screen order.
	defaults delete app.justmaple.designaudit >/dev/null 2>&1 || true
	open -g -n -F "$APP" --env MAPLE_DESIGN_AUDIT="$state" --env MAPLE_DESIGN_AUDIT_ROOT="$FIXTURE"
	for _ in $(seq 1 60); do
		[[ -f "$READY" ]] && break
		sleep 0.5
	done
	if [[ ! -f "$READY" ]]; then
		echo "$id: the app never reported the state drawn; skipped" >&2
		continue
	fi
	pid=$(pgrep -nf "$APP/Contents/MacOS/") || {
		echo "$id: the app quit before the capture; skipped" >&2
		continue
	}
	wid=$("$WORK/window-id" "$pid") || {
		echo "$id: no window on screen; skipped" >&2
		continue
	}
	screencapture -x -o -l "$wid" "$OUT/$id.png"
	if [[ -s "$READY" ]]; then cp "$READY" "$OUT/$id.notes"; else rm -f "$OUT/$id.notes"; fi
	width=$(sips -g pixelWidth "$OUT/$id.png" | awk '/pixelWidth/{print $2}')
	[[ "$width" == 1512 || "$width" == 3024 ]] || echo "$id: captured $width px wide, not 1512 pt" >&2
	echo "$id -> $OUT/$id.png"
done <"$WORK/mac-screens.tsv"
pkill -f "$APP/Contents/MacOS/" 2>/dev/null || true
/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister -u "$APP" 2>/dev/null || true
