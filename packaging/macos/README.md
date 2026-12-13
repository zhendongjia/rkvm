# rkvm on Apple silicon

This is an experimental ARM64 client. The Linux server owns the physical
keyboard and mouse. The Mac receives input via Apple's Core Graphics API.
The public build is ad-hoc signed, the installer is unsigned, and neither has been
notarized. Use only a build you trust. If macOS or your organization blocks
the package, follow your Mac administrator's approved installation process.

## Setup

1. Extract `rkvm-macos-arm64.tar.gz`. Put the server's public
   `certificate.pem` alongside `setup.command`. Keep the server private key
   on Linux. Compare the printed SHA-256 fingerprint with the server's copy.
2. In a local Terminal in that folder, run **one** command as the signed-in
   user. The installer asks for administrator approval.
   - `bash setup.command` installs the client for your desktop session.
   - `bash setup.command --login-window` also enables the experimental
     login-window agent. Use this only with a server you trust to control
     this Mac before sign-in. It installs a second, root-only configuration.
3. Enter the server address with port (e.g. `kvm.local:5258`), a unique ID
   (default `mac-m1`), and the shared rkvm password. The password stays
   in the local restricted TOML files. It is unrelated to the Mac password.
4. Allow **rkvm** to post events when macOS requests authorization. If
   needed, add `/Library/Application Support/rkvm/rkvm.app` under System
   Settings → Privacy & Security → Accessibility. Updates may require
   approval again. Only opening the app without arguments requests access.
   The agents check authorization before connecting and at each heartbeat.
5. For fixed order on an ID-aware server, set
   `client-order = ["win-desktop", "mac-m1"]` in its existing server
   configuration and restart the server. Check the registration log for
   both IDs. With the example shortcut, press and release left Ctrl and
   left Alt to cycle from Linux to Windows to Mac and back to Linux.

## Keymap editor

Open **rkvm Keymap.app** in the extracted folder or copy it to your
Applications folder. It edits only `~/Library/Application Support/rkvm/keymap.json`
for the signed-in desktop. The optional login-window agent uses a separate
configuration. Saving validates with the local client in `~/Applications/rkvm.app`
or the installed system client, then replaces the table atomically.

On an empty table choose **左 Shift 单击切换输入法 · Mac**, then **保存并应用**.
With ABC and Pinyin enabled, a short tap now switches between the two.
The default cutoff is 220 ms. Shift plus another key continues to work
immediately. Turn a rule off or delete it and save to restore normal input.
No system keyboard shortcut or extra Accessibility approval for the editor
is needed. The client must be a version with `--check-keymap` support.

## What to check on the Mac

While the Mac is running, new keyboard presses, mouse movements, clicks
and scrolling report local user activity to macOS so a sleeping display can
wake. Heartbeats, synthetic repeats and key releases do not keep it awake.
This does not wake a fully sleeping computer or unlock the session.

Pointer moves, drags, clicks and wheel events use the active display bounds,
including displays to the left of or above the main one. To check edge
handling, move past an edge, reverse slightly, and scroll over a window.
The pointer should return immediately and the window should receive scrolling.

Keep a local keyboard available for the first test. Check typing, Command
shortcuts (Meta/Windows key), Option (Alt), repeat, movement, drag and scroll
in an unlocked session first. Try switching away with a held key. Absolute
touch input and the PC power key are unsupported. Volume keys are mapped
to keyboard events and may not drive all audio devices.

The optional agent uses the macOS LoginWindow session after macOS starts.
It takes effect on the next logout. Check server logs for a new registration
and test cursor movement first. A running agent or successful connection
does not prove the login window accepts synthetic input. Permission can
differ from the desktop. If permission is missing the agent stays offline.
Locking a signed-in desktop, fast user switching, and logging out are
separate scenarios. Test each on your installed macOS version.

**FileVault** can require disk unlock before macOS starts the agent. Neither
agent runs at the preboot screen. Keep FileVault enabled if in use. This
client does not automate account login or store a Mac login password.

## Keep the same signing identity across local updates

Ad-hoc signatures change with the executable. To keep the same app identity,
use one dedicated code signing identity in your Mac keychain. You can create
a self-signed Code Signing certificate in Keychain Access for local use.
Keep its private key on that Mac. This does not notarize the app.

Use the 40-character certificate fingerprint from
`security find-identity -p codesigning`. Set `RKVM_MACOS_SIGN_IDENTITY` or
save the fingerprint alone in
`~/Library/Application Support/rkvm/signing-identity`. The build script uses
that identity before it creates the package. If configured signing fails,
the build stops. Without a configured identity it uses ad-hoc signing.

For a user-installed app, verify the downloaded package first, expand it
with `pkgutil --expand-full`, then run the following on the **staged** app
before replacing the old one. Use the same identity and install path for
future updates.

```sh
bash sign-app.sh "$stage/Payload/Library/Application Support/rkvm/rkvm.app"
```

The helper requires a local identity by default. The first change from an
ad-hoc build may require new Accessibility approval. Before switching, keep
local input available and compare the designated requirements of successive
signed builds with `codesign -d -r- /path/to/rkvm.app`. macOS retains control
of permissions. Installing an unmodified public package later replaces the
locally signed app with an ad-hoc build.

## Service and removal

The per-user configuration and certificate live in
`~/Library/Application Support/rkvm`. Launchd retries after disconnects.
Inspect desktop status or run in the foreground for diagnostics.

```sh
label=com.github.zhendongjia.rkvm
launchctl print "gui/$(id -u)/$label"
launchctl bootout "gui/$(id -u)/$label"
cd "$HOME/Library/Application Support/rkvm"
"/Library/Application Support/rkvm/rkvm.app/Contents/MacOS/rkvm-client" client.toml
# After stopping the foreground client with Ctrl+C
launchctl bootstrap "gui/$(id -u)" "$HOME/Library/LaunchAgents/$label.plist"
```

To disable the optional login-window agent and remove its separate config,
run `bash setup.command --disable-login-window` from the extracted folder.
To remove the desktop agent, boot it out as above and remove
`~/Library/LaunchAgents/com.github.zhendongjia.rkvm.plist`. Remove the two
rkvm support directories only when no other users need the client and you
are ready to discard the configuration. Revoke rkvm's access in System Settings.

## Build

On an Apple silicon Mac with Rust and Xcode command line tools, run
`bash packaging/macos/build.sh` at the repository root. The resulting
archive and checksum are in `dist/`. The package contains no active
LaunchAgent, password or certificate.
