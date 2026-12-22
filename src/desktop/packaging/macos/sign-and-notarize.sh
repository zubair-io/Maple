#!/bin/bash
# Sign Maple Syrup with the Developer ID certificate and notarize it (#6790). Publishes nothing.
# Usage: sign-and-notarize.sh <ad hoc .zip from bundle.py build> <output dir>
set -euo pipefail
umask 077
: "${RUNNER_TEMP:?}" "${MACOS_CERT_P12_BASE64:?}" "${MACOS_CERT_PASSWORD:?}" "${APPLE_TEAM_ID:?}"
: "${AC_PRIVATE_KEY:?}" "${AC_KEY_ID:?}" "${AC_ISSUER_ID:?}"
ADHOC_ZIP="$1"
OUTPUT="$2"
BUNDLE="$(dirname "$0")/bundle.py"
WORK="$(mktemp -d "$RUNNER_TEMP/maple-syrup-signing.XXXXXX")"
KEYCHAIN="$WORK/signing.keychain-db"
KEYCHAIN_PASSWORD="$(openssl rand -hex 32)"
security list-keychains -d user >"$WORK/keychains.before"
cleanup() {
	# Only the temporary keychain is removed; the runner's search list is put back.
	xargs security list-keychains -d user -s <"$WORK/keychains.before"
	security delete-keychain "$KEYCHAIN" >/dev/null 2>&1 || true
	rm -rf "$WORK"
}
trap cleanup EXIT

printf '%s' "$MACOS_CERT_P12_BASE64" | openssl base64 -d -A >"$WORK/cert.p12"
security create-keychain -p "$KEYCHAIN_PASSWORD" "$KEYCHAIN"
security set-keychain-settings -lut 7200 "$KEYCHAIN"
security unlock-keychain -p "$KEYCHAIN_PASSWORD" "$KEYCHAIN"
security import "$WORK/cert.p12" -k "$KEYCHAIN" -P "$MACOS_CERT_PASSWORD" -T /usr/bin/codesign -T /usr/bin/security
security set-key-partition-list -S apple-tool:,apple:,codesign: -s -k "$KEYCHAIN_PASSWORD" "$KEYCHAIN" >/dev/null
xargs security list-keychains -d user -s "$KEYCHAIN" <"$WORK/keychains.before"
rm "$WORK/cert.p12"
IDENTITY="$(security find-identity -v -p codesigning "$KEYCHAIN" |
	awk -v team="($APPLE_TEAM_ID)" '/Developer ID Application/ && index($0, team) { print $2; exit }')"
[ -n "$IDENTITY" ] || {
	echo "No Developer ID Application identity for team $APPLE_TEAM_ID in the certificate"
	exit 1
}

ditto -x -k "$ADHOC_ZIP" "$WORK/app"
APP="$WORK/app/Maple Syrup.app"
python3 "$BUNDLE" sign "$APP" --identity "$IDENTITY"
printf '%s' "$AC_PRIVATE_KEY" >"$WORK/AuthKey.p8"
python3 "$BUNDLE" notarize "$APP" --output-dir "$OUTPUT" \
	--key "$WORK/AuthKey.p8" --key-id "$AC_KEY_ID" --issuer "$AC_ISSUER_ID"
