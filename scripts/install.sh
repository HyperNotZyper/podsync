#!/usr/bin/env bash
# Builds PodSync and installs it for the current user:
#   ~/.local/bin/podsync, a menu entry and an icon. No root needed.
# Run again to update. Remove with: scripts/install.sh --uninstall
set -euo pipefail
cd "$(dirname "$0")/.."

bin="$HOME/.local/bin/podsync"
desktop="${XDG_DATA_HOME:-$HOME/.local/share}/applications/podsync.desktop"
icons="${XDG_DATA_HOME:-$HOME/.local/share}/icons/hicolor"

if [[ "${1:-}" == "--uninstall" ]]; then
  rm -f "$bin" "$desktop" "$icons/32x32/apps/podsync.png" "$icons/48x48/apps/podsync.png" "$icons/128x128/apps/podsync.png" \
    "$icons/256x256/apps/podsync.png"
  echo "PodSync removed. Settings and logs stay in ~/.config/podsync and ~/.local/share/podsync."
  exit 0
fi

for tool in pnpm cargo; do
  command -v "$tool" >/dev/null || { echo "Install $tool first (see "Requirements" in the README)." >&2; exit 1; }
done

pnpm install --frozen-lockfile
pnpm tauri build --no-bundle

install -Dm755 target/release/podsync "$bin"
install -Dm644 packaging/podsync.desktop "$desktop"
install -Dm644 src-tauri/icons/32x32.png "$icons/32x32/apps/podsync.png"
install -Dm644 src-tauri/icons/48x48.png "$icons/48x48/apps/podsync.png"
install -Dm644 src-tauri/icons/128x128.png "$icons/128x128/apps/podsync.png"
install -Dm644 src-tauri/icons/128x128@2x.png "$icons/256x256/apps/podsync.png"
update-desktop-database -q "$(dirname "$desktop")" 2>/dev/null || true

echo "Installed. Start PodSync from the menu or with: podsync"
