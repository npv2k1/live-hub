#!/bin/zsh
set -euo pipefail
cd "${0:A:h:h}"
identity=$(scripts/dev-identity.sh)
app="$PWD/target/release/bundle/macos/LiveHub Dev.app"

pnpm tauri build --config src-tauri/tauri.dev.conf.json --bundles app
if [[ "$(plutil -extract CFBundleIdentifier raw "$app/Contents/Info.plist")" != io.github.npv2k1.livehub.dev ]]; then
  print -u2 "Unexpected bundle ID, aborting signing."
  exit 1
fi
codesign --force --sign "$identity" "$app"
scripts/verify-dev.sh "$app"
