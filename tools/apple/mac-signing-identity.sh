#!/usr/bin/env bash
# Prints the certificate that a Mac app opened on this Mac is signed with, for `codesign --sign`.
#
# The keychain remembers "Always Allow" by an app's signature. An ad hoc signature is a new app
# after every build, so it asks again; a certificate keeps the app the same.
# MAPLE_SIGN_IDENTITY picks one of several, or "-" for an ad hoc signature on a machine without one.
set -euo pipefail

if [[ -n ${MAPLE_SIGN_IDENTITY:-} ]]; then
	echo "$MAPLE_SIGN_IDENTITY"
	exit
fi
found=$(security find-identity -v -p codesigning | awk '/"Developer ID Application: / { print $2 }' | sort -u)
case $(grep -c . <<<"$found" || true) in
1) echo "$found" ;;
0)
	echo "No Developer ID Application certificate in the keychain; MAPLE_SIGN_IDENTITY=- signs ad hoc." >&2
	exit 1
	;;
*)
	echo "Several Developer ID Application certificates in the keychain; pick one with MAPLE_SIGN_IDENTITY." >&2
	exit 1
	;;
esac
