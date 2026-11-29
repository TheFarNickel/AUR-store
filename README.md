<div align="center">
  <img src="assets/aur-store.png" width="108" height="108" alt="AUR Store" />
  <h1>AUR Store</h1>
  <p>
    A lightweight, native <strong>GUI (GTK4 + Libadwaita)</strong> and <strong>TUI (Ratatui)</strong> package store written in Rust for Arch Linux Official Repositories and the AUR.
  </p>
  <p>
    <img src="https://img.shields.io/badge/Arch_Linux-1793D1?style=flat-square&logo=archlinux&logoColor=white" alt="Arch Linux" />
    <img src="https://img.shields.io/badge/Rust-000000?style=flat-square&logo=rust&logoColor=white" alt="Rust" />
    <img src="https://img.shields.io/badge/GTK4_%2B_Libadwaita-4A86CF?style=flat-square&logo=gtk&logoColor=white" alt="GTK4 + Libadwaita" />
    <img src="https://img.shields.io/badge/Ratatui-TUI-333333?style=flat-square" alt="Ratatui TUI" />
    <img src="https://img.shields.io/badge/License-MIT-green?style=flat-square" alt="MIT License" />
  </p>
</div>

---

## Quick Install

Install both **GUI + TUI**:
```bash
curl -fsSL https://raw.githubusercontent.com/TheFarNickel/AUR-store/main/install.sh | bash
```

Install **GUI only**:
```bash
curl -fsSL https://raw.githubusercontent.com/TheFarNickel/AUR-store/main/install.sh | bash -s -- gui
```

Install **TUI only** (zero GTK4/Libadwaita dependency):
```bash
curl -fsSL https://raw.githubusercontent.com/TheFarNickel/AUR-store/main/install.sh | bash -s -- tui
```

> Binaries are installed to `~/.local/bin/` and desktop entries + app icon are registered under `~/.local/share/`.

---

## Two Frontends, One Rust Core

| Variant | Binary | Toolkit | Runtime Dependencies | Best For |
| --- | --- | --- | --- | --- |
| **GUI** | `aur-store` | GTK4 + Libadwaita | `gtk4`, `libadwaita`, `pacman`, `polkit` | Native desktop browsing with system icon themes |
| **TUI** | `aur-store-tui` | Ratatui + Crossterm | `pacman`, `polkit` | Keyboard-driven workflows, SSH, minimal/headless setups |

Both frontends share the exact same async Rust backend (`pacman` CLI with `LC_ALL=C`, AUR RPC v5, `vercmp`, and sequential `pkexec`/`paru`/`yay`/`makepkg` task runner).

---

## Features

- **Official Repositories & AUR:** Unified search, installed package browser (`All`, `Explicit`, `AUR`), and system + AUR update checker.
- **Category & Infinite-Scroll Discovery:** Browse curated and continuously expanding feeds across `All`, `Browsers`, `Dev`, `Gaming`, `Media`, `Chat & Office`, and `Utilities`.
- **Native App Icons (GUI):** Automatically resolves icons from your active Linux icon theme (Papirus, Breeze, Adwaita, hicolor) and `.desktop` entries.
- **PKGBUILD Inspection:** Preview AUR `PKGBUILD` files directly inside the app before installing.
- **Safe Task Execution:** Sequential write queue with `/var/lib/pacman/db.lck` detection, native `pkexec` authentication, live log streaming, and clean process-group cancellation (`SIGTERM`).
- **Non-Blocking UI:** All network I/O and subprocesses run on a background Tokio runtime so the interface never freezes.

---

## Arch Split Packages (`makepkg`)

`packaging/PKGBUILD` builds two independent Arch packages (`aur-store` and `aur-store-tui`) so you can install either one or both:

```bash
git clone https://github.com/TheFarNickel/AUR-store.git
cd AUR-store/packaging
makepkg -s

sudo pacman -U aur-store-*.pkg.tar.zst
sudo pacman -U aur-store-tui-*.pkg.tar.zst
```

---

## Building from Source

```bash
git clone https://github.com/TheFarNickel/AUR-store.git
cd AUR-store

cargo build --release --bins
cargo build --release --no-default-features --features gui --bin aur-store
cargo build --release --no-default-features --features tui --bin aur-store-tui
```

Run unit tests:
```bash
cargo test
```

---

## TUI Keybindings

| Key | Action |
| --- | --- |
| `1` / `2` / `3` | Switch tabs (`Search` / `Installed` / `Updates`) |
| `/` | Focus search or filter input (`Enter` apply, `Esc` exit input) |
| `j` / `k` or `Up` / `Down` | Move selection (`PgUp` / `PgDn` jump 10 items) |
| `s` | Cycle source filter (`All` / `Official` / `AUR`) |
| `Tab` / `Shift+Tab` | Cycle categories |
| `i` | Install or remove selected package |
| `u` / `U` | Update selected package / Update all packages |
| `p` | Toggle AUR `PKGBUILD` preview (`J` / `K` to scroll) |
| `l` / `c` | Toggle task log drawer / Cancel active operation |
| `r` | Refresh current view |
| `q` | Quit |

---

## Also Check Out

<table>
  <tr>
    <td><img src="assets/flatstore-icon.png" width="44" height="44" alt="Flatstore" /></td>
    <td>
      <strong>Enjoy this store? Consider installing <a href="https://github.com/whilnew/flatstore">Flatstore</a> too.</strong><br />
      A fast and lightweight Flatpak application store and manager for Linux.
    </td>
  </tr>
</table>
