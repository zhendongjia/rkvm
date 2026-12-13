#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
app=${1:?Absolute path of a new rkvm Keymap.app}
[[ $app = /*.app && ! -e $app ]]
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
xcrun swiftc -O -target arm64-apple-macosx11.0 keymap.swift -o "$app/Contents/MacOS/rkvm-keymap"
install -m 644 ../keymap.html "$app/Contents/Resources/keymap.html"
plist="$app/Contents/Info.plist"
install -m 644 Info.plist "$plist"
plutil -replace CFBundleIdentifier -string com.github.zhendongjia.rkvm.keymap "$plist"
plutil -replace CFBundleName -string "rkvm Keymap" "$plist"
plutil -replace CFBundleDisplayName -string "rkvm Keymap" "$plist"
plutil -replace CFBundleExecutable -string rkvm-keymap "$plist"
plutil -remove LSUIElement "$plist"
plutil -lint "$plist"
# Standalone editor needs no Accessibility entitlement or input permission.
codesign --force --sign - "$app"
codesign --verify --strict "$app"
