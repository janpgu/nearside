#!/bin/bash
set -euo pipefail

cd "$(dirname "$0")/../.."
archive=${RUNNER_TEMP:?}/Nearside.xcarchive
xcodebuild -quiet -project ios/Nearside.xcodeproj -scheme Nearside \
  -configuration Release -destination 'generic/platform=iOS' \
  -archivePath "$archive" "$@" archive
python3 ios/Release/verify.py "$archive"
