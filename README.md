<p align="center">
  <img src="assets/aur-store.png" width="96" height="96" alt="AUR Store Icon" />
</p>

# AUR Store

Lightweight, native **GUI (GTK4 + Libadwaita)** and **TUI (Ratatui)** App Store written in Rust for **Arch Linux** (Official Repositories + AUR).

## Quick Install

**Both (GUI + TUI):**
```bash
curl -fsSL https://raw.githubusercontent.com/TheFarNickel/AUR-store/main/install.sh | bash
```

**GUI only:**
```bash
curl -fsSL https://raw.githubusercontent.com/TheFarNickel/AUR-store/main/install.sh | bash -s -- gui
```

**TUI only (no GTK4/Libadwaita required):**
```bash
curl -fsSL https://raw.githubusercontent.com/TheFarNickel/AUR-store/main/install.sh | bash -s -- tui
```

## Features

- **Two frontends, one shared Rust backend:**
  - `aur-store` — Native GTK4 + Libadwaita desktop app with real system icon theme resolution and infinite-scroll category discovery.
  - `aur-store-tui` — Fast keyboard-driven Ratatui terminal app with zero GTK4/Libadwaita runtime dependency.
- **Official Repos + AUR:** Queries official repositories via `pacman` (`LC_ALL=C`) and AUR via AUR RPC v5.
- **Discovery & Categories:** Browse curated & infinite-scroll feeds across `All`, `Browsers`, `Dev`, `Gaming`, `Media`, `Chat & Office`, and `Utilities`.
- **Safe & Transparent:** Preview AUR `PKGBUILD` before installing, elevate privileges via `pkexec`, detect `/var/lib/pacman/db.lck`, stream live build logs, and cancel cleanly by process group (`SIGTERM`).

## Arch Split Packages (`makepkg`)

```bash
git clone https://github.com/TheFarNickel/AUR-store.git && cd AUR-store/packaging
makepkg -s
sudo pacman -U aur-store-*.pkg.tar.zst
sudo pacman -U aur-store-tui-*.pkg.tar.zst
```

## TUI Keybindings

| Key | Action |
| --- | --- |
| `1` / `2` / `3` | Switch tabs (`Search` / `Installed` / `Updates`) |
| `/` | Focus search / filter (`Enter` apply, `Esc` cancel) |
| `j` / `k` or `↑` / `↓` | Navigate package list (auto-loads more near bottom) |
| `s` | Cycle source filter (`All` / `Official` / `AUR`) |
| `Tab` / `Shift+Tab` | Cycle categories |
| `i` | Install / Remove selected package |
| `u` / `U` | Update selected / Update all packages |
| `p` | Toggle AUR `PKGBUILD` preview (`J`/`K` to scroll) |
| `l` / `c` | Toggle task log drawer / Cancel running task |
| `q` | Quit |

## Also Check Out

Enjoy this store? Consider installing [Flatstore](https://github.com/whilnew/flatstore) too — a fast and lightweight Flatpak application store for Linux!
