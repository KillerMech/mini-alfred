#!/usr/bin/env bash
# Build Alfred (frontend + release binary), install it to ~/.local/bin, and (re)start the launchd service.
set -euo pipefail
cd "$(dirname "$0")/.."

LABEL="com.alfred.server"
BIN="$HOME/.local/bin/alfred"
PLIST="$HOME/Library/LaunchAgents/$LABEL.plist"
LOG="$HOME/Library/Logs/alfred.log"

echo "==> Building frontend"
(cd frontend && npm ci --silent && npm run build --silent)

echo "==> Building release binary"
cargo build --release --quiet

mkdir -p "$(dirname "$BIN")" "$(dirname "$PLIST")" "$(dirname "$LOG")"
install -m 755 target/release/alfred "$BIN"

if [ ! -f "$HOME/.config/alfred/config.toml" ]; then
  "$BIN" init
fi

cat > "$PLIST" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>$LABEL</string>
  <key>ProgramArguments</key>
  <array><string>$BIN</string><string>serve</string></array>
  <key>RunAtLoad</key><true/>
  <key>KeepAlive</key><true/>
  <key>ThrottleInterval</key><integer>10</integer>
  <key>WorkingDirectory</key><string>$HOME</string>
  <key>EnvironmentVariables</key>
  <dict><key>RUST_LOG</key><string>alfred=info</string></dict>
  <key>StandardOutPath</key><string>$LOG</string>
  <key>StandardErrorPath</key><string>$LOG</string>
</dict>
</plist>
PLIST

echo "==> (Re)starting service"
launchctl bootout "gui/$(id -u)/$LABEL" 2>/dev/null || true
# bootout is asynchronous; wait for the old instance to be gone, then retry bootstrap briefly.
for _ in $(seq 1 20); do launchctl print "gui/$(id -u)/$LABEL" >/dev/null 2>&1 || break; sleep 0.5; done
for i in 1 2 3 4 5; do launchctl bootstrap "gui/$(id -u)" "$PLIST" && break; sleep 1; done
sleep 2
launchctl print "gui/$(id -u)/$LABEL" | grep -E "state|pid" | head -2
echo "Logs: $LOG"
tail -5 "$LOG" || true
