#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$SCRIPT_DIR"

cargo build --release --bins

mkdir -p "$HOME/.local/bin"
mkdir -p "$HOME/.local/share/applications"

install -Dm755 "target/release/aur-store" "$HOME/.local/bin/aur-store"
install -Dm755 "target/release/aur-store-tui" "$HOME/.local/bin/aur-store-tui"

sed "s|^Exec=aur-store$|Exec=$HOME/.local/bin/aur-store|" \
    packaging/aur-store.desktop > "$HOME/.local/share/applications/aur-store.desktop"
sed "s|^Exec=aur-store-tui$|Exec=$HOME/.local/bin/aur-store-tui|" \
    packaging/aur-store-tui.desktop > "$HOME/.local/share/applications/aur-store-tui.desktop"

if [ -f "assets/aur-store.png" ]; then
    install -Dm644 "assets/aur-store.png" "$HOME/.local/share/icons/hicolor/256x256/apps/aur-store.png"
fi
if [ -f "assets/aur-store.svg" ]; then
    install -Dm644 "assets/aur-store.svg" "$HOME/.local/share/icons/hicolor/scalable/apps/aur-store.svg"
fi

if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$HOME/.local/share/applications" >/dev/null 2>&1 || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1 && [ -d "$HOME/.local/share/icons/hicolor" ]; then
    gtk-update-icon-cache -f -t "$HOME/.local/share/icons/hicolor" >/dev/null 2>&1 || true
fi

echo "Installed aur-store (GUI) and aur-store-tui (TUI) to ~/.local/bin and ~/.local/share/applications."
