#!/usr/bin/env bash
# The browse design audit, end to end.
#
#   run.sh design <work dir>                        render the design screens
#   run.sh mac <work dir> <run label> [<Maple.app>] capture the Mac app
#   run.sh report <work dir> <site dir>             build the audit page
#
# TRANSIT_BROWSE defaults to ~/Projects/_Transit/browse, the design's
# prototype folder. It is copied into <work dir>/proto and built there, so
# the design folder itself is never written to.
set -euo pipefail

HERE=$(cd "$(dirname "$0")" && pwd)
REPO=$(cd "$HERE/../../.." && pwd)
TRANSIT_BROWSE=${TRANSIT_BROWSE:-$HOME/Projects/_Transit/browse}
cmd=$1
WORK=$2
mkdir -p "$WORK"
WORK=$(cd "$WORK" && pwd)

case "$cmd" in
design)
	rm -rf "$WORK/proto"
	cp -R "$TRANSIT_BROWSE" "$WORK/proto"
	python3 "$WORK/proto/build.py" >/dev/null
	# Playwright comes from the web workspace's dependencies.
	NODE_PATH="${NODE_PATH:-$REPO/src/web/node_modules}" \
		node "$HERE/design-export.cjs" "$WORK/proto" "$WORK/design" "${3:-}"
	;;
mac)
	RUN=$3
	APP=${4:-}
	if [[ -z "$APP" ]]; then
		products=$(cd "$REPO/src/apple" && xcodebuild -project Maple.xcodeproj -scheme Maple \
			-destination 'platform=macOS' -showBuildSettings 2>/dev/null |
			awk '/ BUILT_PRODUCTS_DIR =/{print $3; exit}')
		APP="$products/Maple.app"
	fi
	bash "$HERE/capture-mac.sh" "$APP" "$WORK" "$RUN" "${5:-}"
	;;
report)
	python3 "$HERE/report.py" "$WORK" "$3"
	;;
*)
	echo "usage: run.sh design|mac|report <work dir> ..." >&2
	exit 2
	;;
esac
