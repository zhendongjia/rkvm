#!/bin/bash
set -euo pipefail
export LC_ALL=C
render_config() {
    local endpoint=$1 id=$2 password=$3 port
    if [[ ! $endpoint =~ ^([A-Za-z0-9._-]+|\[[0-9a-fA-F:]+\]):([0-9]{1,5})$ ]]; then
        echo "Use hostname:port, IPv4:port or [IPv6]:port" >&2
        return 1
    fi
    port=$((10#${BASH_REMATCH[2]}))
    if ((port < 1 || port > 65535)) || [[ ! $id =~ ^[A-Za-z0-9._-]{1,64}$ ]]; then
        echo "Invalid port or client ID" >&2
        return 1
    fi
    if [[ -z $password || $password =~ [[:cntrl:]] ]]; then
        echo "The shared password must be nonempty and contain no control characters" >&2
        return 1
    fi
    password=${password//\\/\\\\}
    password=${password//\"/\\\"}
    printf 'server = "%s"\nclient-id = "%s"\ncertificate = "certificate.pem"\npassword = "%s"\n' \
        "$endpoint" "$id" "$password"
}

[[ ${BASH_SOURCE[0]} = "$0" ]] || return 0
umask 077
cd "$(dirname "$0")"
if [[ $(uname -s) != Darwin || $(uname -m) != arm64 || $EUID -eq 0 ]]; then
    echo "Run from the Mac desktop as the signed-in user on Apple silicon." >&2
    exit 1
fi
label=com.github.zhendongjia.rkvm
service="/Library/Application Support/rkvm"
data="$HOME/Library/Application Support/rkvm"
agent="$HOME/Library/LaunchAgents/$label.plist"
login="/Library/LaunchAgents/$label.login.plist"
case "${1:-}" in
    --disable-login-window)
        sudo /bin/rm -f "$login" "$service/client.toml" "$service/certificate.pem"
        echo "Login-window mode disabled for the next logout. Desktop settings retained."
        exit 0 ;;
    --login-window)
        echo "Experimental login-window mode also installs an administrator-only configuration."
        echo "The trusted server can send input before sign-in if macOS authorizes the app."
        echo "This does not cover FileVault startup unlock." ;;
    "")
        if [[ -e $login ]]; then
            echo "Use --login-window to update both configurations or --disable-login-window first." >&2
            exit 1
        fi ;;
    *) echo "Usage: $0 [--login-window | --disable-login-window]" >&2; exit 1 ;;
esac
echo "macOS $(sw_vers -productVersion)"
fdesetup status || echo "FileVault status unavailable"
if [[ ! -f certificate.pem ]]; then
    echo "Put the server's public certificate.pem next to setup.command and run again." >&2
    exit 1
fi
/usr/bin/openssl x509 -in certificate.pem -noout -fingerprint -sha256
echo "Verify the certificate fingerprint against your server before continuing."
read -r -p "Server (host:port): " endpoint
read -r -p "Client ID [mac-m1]: " client_id
IFS= read -r -s -p "Shared rkvm password: " password
printf '\n'
tmp=$(mktemp -d)
trap 'rm -f "$tmp/client.toml" "$tmp/agent.plist"; rmdir "$tmp"' EXIT
render_config "$endpoint" "${client_id:-mac-m1}" "$password" > "$tmp/client.toml"
unset password

# Only the signed app and inactive templates are in the package. Never run
# the network client from an administrator's shell or a user-writable script.
sudo /usr/sbin/installer -pkg "$PWD/rkvm.pkg" -target /
codesign --verify --strict "$service/rkvm.app"
mkdir -p "$data" "$HOME/Library/LaunchAgents"
chmod 700 "$data"
cp "$service/agent.plist" "$tmp/agent.plist"
plutil -replace WorkingDirectory -string "$data" "$tmp/agent.plist"
plutil -lint "$tmp/agent.plist"
domain="gui/$(id -u)"
if launchctl print "$domain/$label" >/dev/null 2>&1; then
    launchctl bootout "$domain/$label"
fi
install -m 600 certificate.pem "$data/certificate.pem"
install -m 600 "$tmp/client.toml" "$data/client.toml"
install -m 600 "$tmp/agent.plist" "$agent"
if [[ ${1:-} = --login-window ]]; then
    sudo /usr/bin/install -o root -g wheel -m 600 certificate.pem "$service/certificate.pem"
    sudo /usr/bin/install -o root -g wheel -m 600 "$tmp/client.toml" "$service/client.toml"
    sudo /usr/bin/install -o root -g wheel -m 644 "$service/login-window.plist" "$login"
    echo "The optional agent will be eligible at the next macOS login window."
fi
echo "Allow rkvm in System Settings > Privacy & Security > Accessibility."
echo "If needed, add $service/rkvm.app manually. An update can require approval again."
open -W "$service/rkvm.app"
launchctl bootstrap "$domain" "$agent"
echo "Desktop agent registered. Check the server for the client ID before switching."
