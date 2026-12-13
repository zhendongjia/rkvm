#!/bin/bash
# Sign a staged rkvm app. Only the build can explicitly opt into ad-hoc signing.
set -euo pipefail
app=${1:?Usage: sign-app.sh /path/to/staged/rkvm.app [--allow-adhoc]}
identity_file="$HOME/Library/Application Support/rkvm/signing-identity"
adhoc=
if [[ ${RKVM_MACOS_SIGN_IDENTITY+x} ]]; then
    identity=$RKVM_MACOS_SIGN_IDENTITY
elif [[ -e "$identity_file" ]]; then
    identity=$(cat "$identity_file")
elif [[ ${2:-} = --allow-adhoc ]]; then
    identity=-
    adhoc=1
else
    echo "No local rkvm signing identity configured" >&2
    exit 1
fi

if [[ -z $adhoc && ! $identity =~ ^[[:xdigit:]]{40}$ ]]; then
    echo "Expected a code signing certificate SHA-1 fingerprint" >&2
    exit 1
fi
bundle=com.github.zhendongjia.rkvm
test "$(plutil -extract CFBundleIdentifier raw -o - "$app/Contents/Info.plist")" = "$bundle"
test "$(plutil -extract CFBundleExecutable raw -o - "$app/Contents/Info.plist")" = rkvm-client
codesign --force --sign "$identity" "$app"
codesign --verify --strict "$app"
if [[ -z $adhoc ]]; then
    codesign --verify --strict -R="identifier \"$bundle\" and certificate leaf = H\"$identity\"" "$app"
fi
