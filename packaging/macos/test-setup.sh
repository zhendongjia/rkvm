#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
# Loading the functions must have no installation or network side effects.
source ./setup.command
test "$(render_config '[::1]:5258' mac-m1 'a "quote"\tail')" = 'server = "[::1]:5258"
client-id = "mac-m1"
certificate = "certificate.pem"
password = "a \"quote\"\\tail"'
for bad in '' 'not an id' 'a/b' 'id"' "$(printf '%065d' 1)"; do
    if render_config localhost:5258 "$bad" test >/dev/null 2>&1; then exit 1; fi
done
for bad in 'mac' 'mac:0' 'mac:65536' 'my"mac:12' 'my mac:12'; do
    if render_config "$bad" mac-m1 test >/dev/null 2>&1; then exit 1; fi
done
if render_config localhost:5258 mac-m1 '' >/dev/null 2>&1; then exit 1; fi
if render_config localhost:5258 mac-m1 $'line\nbreak' >/dev/null 2>&1; then exit 1; fi
echo "Mac configuration tests passed"
