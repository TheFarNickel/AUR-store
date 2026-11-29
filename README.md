# AUR Store

Lightweight, native **GUI (GTK4 + Libadwaita)** and **TUI (Ratatui)** App Store written in Rust for **Arch Linux** (Official Repositories + AUR).

## Features

- **Two frontends, one shared Rust backend:**
  - `aur-store` — Native GTK4 + Libadwaita desktop app with real system icon theme resolution and infinite-scroll category discovery.
  - `aur-store-tui` — Fast keyboard-driven Ratatui terminal app with identical search, discovery, installed, updates, PKGBUILD preview, and live task logs.
- **Official Repos + AUR:** Queries official repositories via `pacman` (`LC_ALL=C`) and AUR via AUR RPC v5.
- **Discovery & Categories:** Browse curated & infinite-scroll feeds across `All`, `Browsers`, `Dev`, `Gaming`, `Media`, `Chat & Office`, and `Utilities`.
- **Safe & Transparent:** Preview AUR `PKGBUILD` before installing, elevate privileges via `pkexec`, detect `/var/lib/pacman/db.lck`, stream live build logs, and cancel cleanly by process group (`SIGTERM`).

## Install (Local User)

```bash
chmod +x install.sh
./install.sh
```

This installs both `aur-store` and `aur-store-tui` into `~/.local/bin/` and registers both desktop entries (`AUR Store` and `AUR Store (TUI)`) in `~/.local/share/applications/`.

## Install (Arch Package via `makepkg`)

```bash
cd packaging
makepkg -si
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
