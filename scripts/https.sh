#!/usr/bin/env bash
# Put Alfred behind Caddy with HTTPS, using Caddy's own local certificate authority.
#
#   ./scripts/https.sh alfred.lan
#
# Caddy listens on 80/443 for that name and forwards to Alfred on 127.0.0.1:<port>.
# Plain http://<name> redirects to https, except http://<name>/alfred-ca.crt, which serves
# the root certificate so each device can install and trust it once (see README).
set -euo pipefail

HOST="${1:?usage: $0 <hostname, e.g. alfred.lan>}"
CFG="$HOME/.config/alfred/config.toml"
CADDYFILE="$HOME/.config/alfred/Caddyfile"
LABEL="com.alfred.caddy"
PLIST="$HOME/Library/LaunchAgents/$LABEL.plist"
LOG="$HOME/Library/Logs/alfred-caddy.log"
CADDY="$(command -v caddy || true)"
CA_DIR="$HOME/Library/Application Support/Caddy/pki/authorities/local"

if [ -z "$CADDY" ]; then
  echo "Caddy is not installed. Run: brew install caddy" >&2
  exit 1
fi
[ -f "$CFG" ] || { echo "No $CFG yet; run ./scripts/install.sh first." >&2; exit 1; }

# Alfred's own port (from [web]); Caddy owns 80/443.
PORT="$(awk '/^\[web\]/{w=1;next} /^\[/{w=0} w && /^port *=/{gsub(/[^0-9]/,"",$0); print; exit}' "$CFG")"
if [ -z "$PORT" ] || [ "$PORT" = "80" ] || [ "$PORT" = "443" ]; then
  cat >&2 <<MSG
Alfred's [web] section in $CFG must move off ports 80/443 first. Set:
  host = "127.0.0.1"
  port = 8765
  public_url = "https://$HOST"
then run ./scripts/install.sh and this script again.
MSG
  exit 1
fi

cat > "$CADDYFILE" <<CADDY
{
	# Don't touch the system trust store (that needs sudo); trust the root by hand instead.
	skip_install_trust
}

http://$HOST {
	handle /alfred-ca.crt {
		root * "$CA_DIR"
		rewrite * /root.crt
		header Content-Type application/x-x509-ca-cert
		file_server
	}
	handle {
		redir https://{host}{uri} 308
	}
}

$HOST {
	tls internal
	reverse_proxy 127.0.0.1:$PORT
}
CADDY
"$CADDY" validate --config "$CADDYFILE" --adapter caddyfile >/dev/null 2>&1 \
  || "$CADDY" validate --config "$CADDYFILE" --adapter caddyfile

mkdir -p "$(dirname "$PLIST")" "$(dirname "$LOG")"
cat > "$PLIST" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>$LABEL</string>
  <key>ProgramArguments</key>
  <array><string>$CADDY</string><string>run</string><string>--config</string><string>$CADDYFILE</string><string>--adapter</string><string>caddyfile</string></array>
  <key>RunAtLoad</key><true/>
  <key>KeepAlive</key><true/>
  <key>ThrottleInterval</key><integer>10</integer>
  <key>WorkingDirectory</key><string>$HOME</string>
  <key>StandardOutPath</key><string>$LOG</string>
  <key>StandardErrorPath</key><string>$LOG</string>
</dict>
</plist>
PLIST

echo "==> (Re)starting Caddy"
launchctl bootout "gui/$(id -u)/$LABEL" 2>/dev/null || true
for _ in $(seq 1 20); do launchctl print "gui/$(id -u)/$LABEL" >/dev/null 2>&1 || break; sleep 0.5; done
for i in 1 2 3 4 5; do launchctl bootstrap "gui/$(id -u)" "$PLIST" && break; sleep 1; done
for _ in $(seq 1 20); do [ -f "$CA_DIR/root.crt" ] && break; sleep 0.5; done

cat <<DONE

Alfred is now at https://$HOST
Trust the root certificate once on each device:
  - This Mac:  sudo security add-trusted-cert -d -r trustRoot -k /Library/Keychains/System.keychain "$CA_DIR/root.crt"
  - Others:    open http://$HOST/alfred-ca.crt on the device and install it (see README, "HTTPS").
Logs: $LOG
DONE
