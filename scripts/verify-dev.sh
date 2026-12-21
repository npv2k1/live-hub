#!/bin/zsh
set -euo pipefail
scripts=${0:A:h}
app=${1:-"$scripts/../target/release/bundle/macos/LiveHub Dev.app"}
identity=$("$scripts/dev-identity.sh")
bundle_id=io.github.npv2k1.livehub.dev

if [[ "$(plutil -extract CFBundleIdentifier raw "$app/Contents/Info.plist")" != "$bundle_id" ]]; then
  print -u2 "Not LiveHub Dev: $app"
  exit 1
fi
# Integrity alone also passes for ad-hoc signatures. Require the exact Keychain certificate.
codesign --verify --strict --deep "$app"
codesign --verify -R="identifier \"$bundle_id\" and anchor apple generic and certificate leaf = H\"$identity\"" "$app"
print "LiveHub Dev: valid Apple Development signature."
