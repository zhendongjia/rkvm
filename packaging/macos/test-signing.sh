#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
export HOME="$tmp"
unset RKVM_MACOS_SIGN_IDENTITY
mkdir -p "$HOME/Library/Application Support/rkvm"
pref="$HOME/Library/Application Support/rkvm/signing-identity"
cp -R "$1" "$tmp/rkvm.app"
app="$tmp/rkvm.app"

# CI has no private identity. Local updates must never silently downgrade.
bash sign-app.sh "$app" --allow-adhoc
codesign --verify --strict "$app"
if bash sign-app.sh "$app"; then exit 1; fi
for bad in '' '-' 'not-a-fingerprint' 'FFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFF'; do
    printf '%s\n' "$bad" > "$pref"
    if bash sign-app.sh "$app" --allow-adhoc; then exit 1; fi
done
echo "Mac signing policy tests passed"
