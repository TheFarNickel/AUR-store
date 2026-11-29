#!/usr/bin/env bash
set -euo pipefail

MODE="${1:-all}"
REPO_URL="https://github.com/TheFarNickel/AUR-store.git"
TMP_DIR=""

cleanup() {
    if [ -n "$TMP_DIR" ] && [ -d "$TMP_DIR" ]; then
        rm -rf "$TMP_DIR"
    fi
}
trap cleanup EXIT

if [ -f "./Cargo.toml" ] && [ -d "./packaging" ]; then
    WORK_DIR="$(pwd)"
elif [ -n "${BASH_SOURCE[0]:-}" ] && [ -f "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/Cargo.toml" ]; then
    WORK_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
else
    TMP_DIR="$(mktemp -d)"
    git clone --depth 1 "$REPO_URL" "$TMP_DIR/AUR-store"
    WORK_DIR="$TMP_DIR/AUR-store"
fi

cd "$WORK_DIR"

install_icon() {
    if [ -f "assets/aur-store.png" ]; then
        install -Dm644 "assets/aur-store.png" "$HOME/.local/share/icons/hicolor/256x256/apps/aur-store.png"
    fi
    if [ -f "assets/aur-store.svg" ]; then
        install -Dm644 "assets/aur-store.svg" "$HOME/.local/share/icons/hicolor/scalable/apps/aur-store.svg"
    fi
}

install_gui() {
    cargo build --release --no-default-features --features gui --bin aur-store
    install -Dm755 "target/release/aur-store" "$HOME/.local/bin/aur-store"
    rm -f "$HOME/.local/share/applications/aur-store.desktop"
    sed "s|^Exec=aur-store$|Exec=$HOME/.local/bin/aur-store|" \
        packaging/io.github.aur_store.App.desktop > "$HOME/.local/share/applications/io.github.aur_store.App.desktop"
}

install_tui() {
    cargo build --release --no-default-features --features tui --bin aur-store-tui
    install -Dm755 "target/release/aur-store-tui" "$HOME/.local/bin/aur-store-tui"
    sed "s|^Exec=aur-store-tui$|Exec=$HOME/.local/bin/aur-store-tui|" \
        packaging/aur-store-tui.desktop > "$HOME/.local/share/applications/aur-store-tui.desktop"
}

mkdir -p "$HOME/.local/bin"
mkdir -p "$HOME/.local/share/applications"

case "$MODE" in
    gui)
        install_gui
        install_icon
        echo "Installed aur-store (GUI) to ~/.local/bin and ~/.local/share/applications."
        ;;
    tui)
        install_tui
        install_icon
        echo "Installed aur-store-tui (TUI) to ~/.local/bin and ~/.local/share/applications."
        ;;
    all)
        cargo build --release --bins
        install -Dm755 "target/release/aur-store" "$HOME/.local/bin/aur-store"
        install -Dm755 "target/release/aur-store-tui" "$HOME/.local/bin/aur-store-tui"
        rm -f "$HOME/.local/share/applications/aur-store.desktop"
        sed "s|^Exec=aur-store$|Exec=$HOME/.local/bin/aur-store|" \
            packaging/io.github.aur_store.App.desktop > "$HOME/.local/share/applications/io.github.aur_store.App.desktop"
        sed "s|^Exec=aur-store-tui$|Exec=$HOME/.local/bin/aur-store-tui|" \
            packaging/aur-store-tui.desktop > "$HOME/.local/share/applications/aur-store-tui.desktop"
        install_icon
        echo "Installed aur-store (GUI) and aur-store-tui (TUI) to ~/.local/bin and ~/.local/share/applications."
        ;;
    *)
        echo "Usage: install.sh [all|gui|tui]"
        exit 1
        ;;
esac

if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$HOME/.local/share/applications" >/dev/null 2>&1 || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1 && [ -d "$HOME/.local/share/icons/hicolor" ]; then
    gtk-update-icon-cache -f -t "$HOME/.local/share/icons/hicolor" >/dev/null 2>&1 || true
fi
