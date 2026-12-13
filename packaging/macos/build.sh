#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/../.."
export MACOSX_DEPLOYMENT_TARGET=11.0
test "$(uname -s)" = Darwin && test "$(uname -m)" = arm64 || exit 1
cargo build --release --locked --target aarch64-apple-darwin -p rkvm-client
bin=target/aarch64-apple-darwin/release/rkvm-client
test "$(lipo -archs "$bin")" = arm64
"$bin" --help
source_dir=packaging/macos
stage=$(mktemp -d)
trap 'rm -rf -- "$stage"' EXIT
root="$stage/payload"
service="$root/Library/Application Support/rkvm"
app="$service/rkvm.app"
bundle="$stage/rkvm-macos-arm64"
mkdir -p "$app/Contents/MacOS" "$bundle" dist
install -m 755 "$bin" "$app/Contents/MacOS/rkvm-client"
install -m 644 "$source_dir/Info.plist" "$app/Contents/Info.plist"
install -m 644 "$source_dir/agent.plist" "$service/agent.plist"
cp "$service/agent.plist" "$service/login-window.plist"
plutil -replace Label -string com.github.zhendongjia.rkvm.login "$service/login-window.plist"
plutil -replace LimitLoadToSessionType -string LoginWindow "$service/login-window.plist"
plutil -lint "$app/Contents/Info.plist" "$service/agent.plist" "$service/login-window.plist"
clang -Wall -Werror "$source_dir/test-input.c" -o "$stage/test-input" \
    -framework CoreGraphics -framework CoreFoundation -framework IOKit
"$stage/test-input"
bash "$source_dir/test-signing.sh" "$app"
bash "$source_dir/sign-app.sh" "$app" --allow-adhoc
# Keep the login-window executable at a fixed, administrator-owned path.
pkgbuild --analyze --root "$root" "$stage/components.plist"
plutil -replace 0.BundleIsRelocatable -bool NO "$stage/components.plist"
pkgbuild --identifier com.github.zhendongjia.rkvm.pkg --version 0.7.1 \
    --root "$root" --ownership recommended --component-plist "$stage/components.plist" \
    "$bundle/rkvm.pkg"
pkgutil --payload-files "$bundle/rkvm.pkg" > "$stage/files"
grep -F 'rkvm.app/Contents/MacOS/rkvm-client' "$stage/files"
grep -F 'rkvm/login-window.plist' "$stage/files"
if grep -Eq 'LaunchAgents/|client\.toml|\.pem$' "$stage/files"; then
    echo "Unexpected configuration or active launch agent in package" >&2
    exit 1
fi
install -m 755 "$source_dir/setup.command" "$bundle/setup.command"
install -m 755 "$source_dir/sign-app.sh" "$bundle/sign-app.sh"
bash "$source_dir/build-editor.sh" "$bundle/rkvm Keymap.app"
"$bin" --check-keymap example/keymap-mac.json
cp "$source_dir/README.md" LICENSE "$bundle/"
bash -n "$bundle/setup.command"
bash "$source_dir/test-setup.sh"
COPYFILE_DISABLE=1 tar -C "$stage" -czf dist/rkvm-macos-arm64.tar.gz rkvm-macos-arm64
(cd dist && shasum -a 256 rkvm-macos-arm64.tar.gz > rkvm-macos-arm64.tar.gz.sha256)
