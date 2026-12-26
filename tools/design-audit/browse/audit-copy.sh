#!/usr/bin/env bash
# Makes the copy of a Debug Maple.app that the audit launches.
#
#   audit-copy.sh <built Maple.app> <destination dir>
#
# The copy gets its own bundle identifier and a signature without the
# sandbox, so its preferences, recent folders and caches never touch the
# Maple the person uses every day (which shares the Debug build's identifier
# and container).
set -euo pipefail

SRC=$1
DEST=$2
IDENTITY=$("$(dirname "$0")/../../apple/mac-signing-identity.sh")
APP="$DEST/Maple Design Audit.app"
rm -rf "$APP"
mkdir -p "$DEST"
cp -R "$SRC" "$APP"
/usr/libexec/PlistBuddy -c 'Set :CFBundleIdentifier app.justmaple.designaudit' "$APP/Contents/Info.plist"
/usr/libexec/PlistBuddy -c 'Set :CFBundleName Maple Design Audit' "$APP/Contents/Info.plist" 2>/dev/null || true
# Without these the copy would claim maple:// links, Maple's document types and
# its extensions from the everyday app once LaunchServices registers it.
for key in CFBundleURLTypes CFBundleDocumentTypes UTExportedTypeDeclarations; do
	/usr/libexec/PlistBuddy -c "Delete :$key" "$APP/Contents/Info.plist" 2>/dev/null || true
done
rm -rf "$APP/Contents/PlugIns" "$APP/Contents/Library"
ENT=$(mktemp)
cat >"$ENT" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>com.apple.security.cs.disable-library-validation</key><true/>
  <key>com.apple.security.get-task-allow</key><true/>
</dict></plist>
PLIST
find "$APP/Contents/Frameworks" -maxdepth 1 \( -name '*.framework' -o -name '*.dylib' \) \
	-exec codesign --force --timestamp=none --sign "$IDENTITY" {} \;
codesign --force --timestamp=none --sign "$IDENTITY" --entitlements "$ENT" "$APP"
rm -f "$ENT"
echo "$APP"
