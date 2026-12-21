#!/bin/zsh
set -euo pipefail

if [[ -n "${APPLE_DEV_IDENTITY:-}" ]]; then
  identity="$APPLE_DEV_IDENTITY"
else
  identity=$(security find-identity -v -p codesigning | awk '/"Apple Development: / { print $2 }')
fi

if [[ -z "$identity" || "$identity" == *$'\n'* || ${#identity} != 40 || "$identity" == *[^0-9A-Fa-f]* ]]; then
  print -u2 "Set APPLE_DEV_IDENTITY to a 40-char SHA-1 hash, or keep exactly one valid 'Apple Development' certificate in Keychain."
  exit 1
fi
print -r -- "$identity"
