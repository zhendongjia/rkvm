# rkvm
[![rkvm](https://img.shields.io/aur/version/rkvm)](https://aur.archlinux.org/packages/rkvm)

rkvm shares a Linux machine's keyboard and mouse with Linux, Windows and
Apple silicon macOS clients.
It is based on a client/server architecture, where server is the machine controlling mouse and keyboard and relays events (mouse move, key presses, ...) to clients.

Switching between different clients is done by a configurable keyboard shortcut.

## Features
- TLS encrypted by default, backed by [rustls](https://github.com/rustls/rustls)
- Display server agnostic (in fact, it doesn't require a display server at all)
- Low overhead

## Per-client keymaps

Open the [offline table editor](packaging/keymap.html) locally, or launch
**rkvm Keymap.app** from the Mac bundle. Add a rule, choose its source and
target, then save. The offline page exports a file. Place `keymap.json`
beside the client's TOML configuration. Keep the same directory permissions
as the configuration, especially for a system service. The editor never
needs the server password. Without a keymap the client keeps its usual keys.

```json
{
  "tap-ms": 220,
  "rules": [
    { "from": "caps-lock", "to": "left-ctrl" },
    { "from": "f8", "to": "left-ctrl+c" },
    { "from": "right-shift", "trigger": "tap", "to": "esc", "enabled": false }
  ]
}
```

- Each source has at most one enabled rule. Use [rkvm key names](switch-keys.md)
  in lowercase. A target can be a key, mouse button, or modifiers followed by
  a final key joined with `+`. Rules apply once, so swaps work. Output support
  depends on the client platform and output mode. Server switching keys are
  processed before the client sees the input.
- The default trigger `map` holds the target for the duration of the source
  press and releases in reverse order. Use `none` to suppress a source.
- The `tap` trigger immediately forwards the original left/right Shift, Ctrl,
  Alt or Meta. A solitary release within `tap-ms` (80–800 ms, default 220)
  adds a target stroke. Other keys, button presses and scrolling cancel it.
  Set `enabled` to false to keep an inactive rule.
- On macOS, `next-input` cycles enabled keyboard input sources directly.
  See the [left Shift example](example/keymap-mac.json). With ABC and Pinyin
  enabled, tapping left Shift alternates between them.

Check a file with `rkvm-client --check-keymap keymap.json` before copying it.
Windows and macOS reload about once a second when all keys are up. Invalid
changes keep the last working table. A missing file restores ordinary input.
On Linux restart the client after changes so virtual device capabilities can
be rebuilt. No server update or wire protocol change is required.

## Requirements
- Apple silicon Mac: see the [ARM64 client setup](packaging/macos/README.md)
  for the desktop agent and optional experimental login-window mode. It
  requires macOS permission to post input and cannot run at FileVault preboot.
- Linux server: the uinput Linux kernel module, enabled by default in most distros. You can confirm that it's enabled in your distro by checking that `/dev/uinput` exists.
- Linux server: libevdev development files (`sudo apt install libevdev-dev` on Debian/Ubuntu)
- Linux server: Clang/LLVM (`sudo apt install clang` on Debian/Ubuntu)
- Windows client: Windows 10 or later. An unlocked desktop works through
  `SendInput` without a driver. Reliable input before logon and on the locked
  or UAC secure desktop requires the optional virtual HID driver in
  `rkvm-windows-driver`.

## Upgrading from 0.6.1

Upgrade the server first. Keep the existing port, certificate, password and
client configuration. This fork accepts v5 (0.6.1) and v6 (0.7.x) on the
same listener. Each connection uses the matching device layout and event
encoding. Only v6 carries the original input bus and device properties.

A new client also works with a v5 TLS server. If the server announces v5
without negotiating an ID, the client reconnects once with v5 and the same
TLS settings. Authentication failures do not trigger version fallback.

## Linux USB output

Linux clients can forward input through a USB device port to another host.
This requires a USB device (OTG) controller, configfs mounted at
`/sys/kernel/config` and the libcomposite module. Set `mode = "usb"` in
`[output]` as shown in `example/client.toml`. USB output supports keyboard
keys, five standard mouse buttons, relative motion and scrolling. Absolute
devices and media keys are unsupported in this mode. Omit `[output]` for
normal Linux uinput, Windows or macOS output.

## Debian/Ubuntu packages

Use `bash packaging/debian/build-deb.sh` for this fork's server-only
`rkvm-server` package. Upstream's combined package is also available with
`cargo install cargo-deb` followed by `cargo deb -p rkvm-deb`. Choose one
package because both install the same server executable. Configure the
services before enabling them.

## Manual installation
If you can, it is strongly recommended to use the [AUR package](https://aur.archlinux.org/packages/rkvm) to install rkvm.  
Note that the master branch can contain untested and breaking changes - for regular use, it is recommended to pick the latest [release](https://github.com/htrefil/rkvm/releases) instead.

```
$ cargo build --release
# cp target/release/rkvm-client /usr/bin/
# cp target/release/rkvm-server /usr/bin/
# cp target/release/rkvm-certificate-gen /usr/bin/ # Optional
# cp systemd/rkvm-client.service /usr/lib/systemd/system/
# cp systemd/rkvm-server.service /usr/lib/systemd/system/
```

On Windows, build or download `rkvm-client.exe` and run it with the client
configuration file:

```
cargo build --release --package rkvm-client
target\\release\\rkvm-client.exe C:\\path\\to\\client.toml
```

The Windows port is a client only. The Linux machine remains the server and
continues to capture the physical keyboard and mouse. `rkvm-server` remains
Linux-only.

To receive input before a user logs on, install the client with an elevated
shell as an automatically started LocalSystem service. Put the executable in
an administrator-only writable directory such as `C:\\Program Files\\rkvm`,
and keep the client configuration, shared password, and server certificate in
an ACL-protected directory such as `C:\\ProgramData\\rkvm`:

```powershell
$binary = '"C:\Program Files\rkvm\rkvm-client.exe" --service "C:\ProgramData\rkvm\client.toml"'
New-Service -Name rkvm-client -BinaryPathName $binary -StartupType Automatic
Start-Service rkvm-client
```

The service starts a LocalSystem desktop agent in the active console session.
It restarts the agent on network failure and can move it between the normal and
logon desktops on logon or logoff. Locking and unlocking deliberately keeps the
same agent so its authenticated network connection is not interrupted. Service
mode therefore does not depend on a user account's startup programs. When the
optional virtual HID driver is installed, the agent uses it in preference to
`SendInput`, and its kernel input path continues to work while the agent stays
on the normal desktop during a lock. Without the driver, current Windows
releases reject input on the secure desktop even from a LocalSystem/UIAccess
agent. Because both the service and driver grant broad input access, keep their
installed files writable only by administrators.

Windows keyboard repeat follows the server's per-device delay and period.
Missing values default to a 500 ms delay and 33 ms period; an explicit zero
disables repeat. Modifier keys, lock keys, and mouse buttons do not repeat.
Held remote keys and buttons are released when a device is removed, a connection
fails or times out, or the client exits normally (including Ctrl+C).
The server also releases held inputs on the old destination when switching
machines, so a held key cannot keep repeating on a still-connected old client.

## Configuration
Keep TLS enabled for existing clients and fixed switching order. For a
trusted, isolated network, upstream also supports explicitly omitting both
`certificate` and `key` on the server and `certificate` on all clients.
That sends every keystroke in plaintext. Both ends must agree on TLS.

After installation:
- Generate a certificate and private key using the `rkvm-certificate-gen` tool or provide your own from other sources.
- For server, place both the certificate and private key in `/etc/rkvm/certificate.pem` and `/etc/rkvm/key.pem` respectively.
- For client, place the certificate to `/etc/rkvm/certificate.pem`.
- Create a config if you haven't done so already.  
  Server:  
  ```
  # cp /usr/share/rkvm/examples/server.toml /etc/rkvm/server.toml
  ```
  Client:
  ```
  # cp /usr/share/rkvm/examples/client.toml /etc/rkvm/client.toml
  ```
  Do not edit the example configs, they will be overwritten by your package manager.
- **Change the password** and optionally reconfigure the network listen address and key bindings for switching clients  
- Since rkvm-server grabs all input, i's a good idea to do a test run first to make sure you won't end up
  being unable to user your keyboard and/or mouse because your display server is not properly configured to receive input from rkvm.

  Run the following command to start rkvm-server for 15 seconds to test that your keyboard, mouse, etc. works properly:
  ```
  # rkvm-server /etc/rkvm/server.toml --shutdown-after 15
  ```

- Enable and start the systemd service.  
  Server:
  ```
  # systemctl enable rkvm-server
  # systemctl start rkvm-server
  ```
  Client:
  ```
  # systemctl enable rkvm-client
  # systemctl start rkvm-client
  ```

### Fixed switching order

To cycle through the server, a Windows desktop and a laptop, set one unique
top-level ID in each client's `client.toml` before any `[output]` table.
Windows Setup also accepts the ID directly.

```toml
# On the desktop
client-id = "win-desktop"
```

```toml
# On the laptop
client-id = "laptop"
```

In the server's `/etc/rkvm/server.toml`, add the two clients in order.

```toml
client-order = ["win-desktop", "laptop"]
```

Restart the affected services after editing their configuration. With the
example shortcut, press and release left Ctrl + left Alt once per step.
The cycle is server → win-desktop → laptop → server, regardless of IP address
or connection order. Offline clients are skipped and rejoin in their original
position. If the active client disconnects, control returns to the server.

Clients without an ID and unlisted clients come after the listed clients in
the original connection-slot order. Omitting `client-order` keeps that order
for everyone. IDs work with this fork's TLS clients on both v5 and v6.
Stock peers without the ID extension still connect without an ID after
password authentication.

IDs are case-sensitive and use 1–64 ASCII letters, digits, dots, underscores
or hyphens. Duplicate entries in the order are invalid. If an ID is already
online, a second connection with that ID is rejected. IDs are routing labels.
All clients still share the password and can claim any available ID.

## Why rkvm and not Barrier/Synergy?
The author of this program had a lot of problems with said programs, namely his keyboard layout (Czech) not being supported properly, which stems from the fact that the programs send characters which it then attempts to translate back into keycodes. rkvm takes a different approach to solving this problem and doesn't assume anything about your keyboard layout -- it sends raw keycodes only.

Additionally, rkvm doesn't even know or care about X, Wayland or any display server that might be in use, because it uses the uinput API with libevdev to read and generate input events.

The Windows client uses the same raw-key event protocol as the Linux client.
It prefers full-state keyboard and mouse reports through the optional virtual
HID driver, and falls back to the Windows input API when the driver is absent.
Absolute devices, touch input, and some special or multimedia keys are not
currently represented by the Windows backend.

## Limitations
- The server and physical input capture remain Linux-only.
- Windows is currently supported as a client only. Direct command-line launches affect only their interactive desktop. Run it as a LocalSystem service and install the virtual HID driver for pre-logon and locked-console input.
- `SendInput` cannot drive the locked/secure desktop, and it cannot generate `Ctrl+Alt+Delete`. Secure-attention-sequence handling through the virtual HID driver has not yet been validated.
- Absolute devices, touch input, and some special or multimedia keys are not currently supported on Windows.
- Input cleanup is best effort after power loss. The virtual HID driver sends
  neutral keyboard and mouse reports when its client handle closes. Without
  the driver, Windows may reject releases because of desktop or integrity-level
  restrictions; see [SendInput](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-sendinput).

## Project structure
- `rkvm-server` - server application code
- `rkvm-client` - client application code
- `rkvm-input` - handles reading from and writing to input devices
- `rkvm-net` - network protocol encoding and decoding
- `rkvm-certificate-gen` - certificate generation tool
- `rkvm-windows-driver` - optional VHF virtual keyboard/mouse driver

[Bincode](https://github.com/servo/bincode) is used for encoding of messages on the network and [Tokio](https://tokio.rs) as an asynchronous runtime.

## Contributions
All contributions, that includes both PRs and issues, are very welcome.

## Donations
If you find rkvm useful, you can donate to the original author and maintainer using [Ko-fi](https://ko-fi.com/htrefil).

## License
[MIT](LICENSE)
