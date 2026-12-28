#!/bin/bash
set -euo pipefail

if [[ ${GITHUB_EVENT_NAME:-} != workflow_dispatch || ${GITHUB_REF:-} != refs/heads/main ]]; then
  echo 'Only manual runs from main can upload.' >&2
  exit 1
fi

: "${APPLE_TEAM_ID:?Missing Apple team ID}" "${ASC_KEY_ID:?Missing key ID}"
: "${ASC_ISSUER_ID:?Missing issuer}" "${ASC_PRIVATE_KEY:?Missing private key}"
archive="${RUNNER_TEMP:?}/Nearside.xcarchive"
test -d "$archive"

umask 077
work=$(mktemp -d "$RUNNER_TEMP/testflight.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
printf '%s\n' "$ASC_PRIVATE_KEY" > "$work/AuthKey.p8"
unset ASC_PRIVATE_KEY

options="$work/ExportOptions.plist"
cp "$(dirname "$0")/ExportOptions.plist" "$options"
plutil -insert teamID -string "$APPLE_TEAM_ID" "$options"
xcodebuild -exportArchive -archivePath "$archive" -exportPath "$work/export" \
  -exportOptionsPlist "$options" -allowProvisioningUpdates \
  -authenticationKeyPath "$work/AuthKey.p8" \
  -authenticationKeyID "$ASC_KEY_ID" -authenticationKeyIssuerID "$ASC_ISSUER_ID"
