# AUR Store — Design Specification

**Date:** 2026-11-29
**Project Directory:** `/home/FarN/.gemini/antigravity/scratch/aur-store`
**Target Platform:** Arch Linux (rolling), GTK4 + Libadwaita, Rust

---

## 1. Purpose & Success Criteria

Build a lightweight, native Linux Desktop GUI App Store written in Rust for Arch Linux that manages both **Official Arch Repositories** (`core`, `extra`, `multilib`) and the **Arch User Repository (AUR)**.

### Goals
- **Lightweight & Native:** Uses system-installed GTK4 + Libadwaita (`gtk4-rs` / `libadwaita-rs`) for low memory footprint (~30–50 MB), fast startup, and native dark/light desktop integration.
- **Reliable on Rolling Arch:** Queries official packages via `pacman` CLI with `LC_ALL=C` (avoiding `libalpm` FFI ABI breakage across major Arch upgrades) and queries AUR via AUR RPC v5 HTTP JSON.
- **Safe & Transparent:** Allows inspecting AUR `PKGBUILD` files before installation, elevates privileges via `pkexec` (native desktop polkit dialog), checks `/var/lib/pacman/db.lck` before writes, and streams live command logs in a collapsible drawer.
- **Responsive UI:** All network I/O and subprocess operations run on a background Tokio runtime, communicating with the GTK main loop via `async-channel` so the UI never freezes.

### Non-Goals (YAGNI)
- Flatpak / Snap support.
- Re-implementing `libalpm` or an AUR transitive dependency graph resolver from scratch.
- Custom theming engine or embedded terminal emulator (a read-only scrolling monospace log view is sufficient).
- Background daemon / system tray polling.

---

## 2. Architecture Overview

The application is split into three cleanly isolated layers:

```
┌──────────────────────────────────────────────────────────┐
│                     UI Layer (src/ui/)                   │
│  GTK4 + Libadwaita (Main Thread, reactive via channels)  │
│  Window ──┬── SearchPage                                 │
│           ├── InstalledPage                              │
│           ├── UpdatesPage                                │
│           ├── DetailPane (+ PKGBUILD viewer)             │
│           └── TaskDrawer (live logs + cancel)            │
└───────────────────────────┬──────────────────────────────┘
                            │ async-channel (Commands / Events)
┌───────────────────────────▼──────────────────────────────┐
│                 Domain Models (src/model.rs)             │
│  PackageSummary, PackageDetail, PackageSource,           │
│  UpdateItem, TaskRequest, TaskEvent, StoreError          │
└───────────────────────────┬──────────────────────────────┘
                            │
┌───────────────────────────▼──────────────────────────────┐
│                 Backend Layer (src/backend/)             │
│  Tokio async runtime (background threads)                │
│  ├── pacman.rs : Official & local DB queries (LC_ALL=C)  │
│  ├── aur.rs    : AUR RPC v5 JSON + PKGBUILD fetch        │
│  └── runner.rs : Sequential write queue (pkexec/paru)    │
└──────────────────────────────────────────────────────────┘
```

---

## 3. Data Model (`src/model.rs`)

- **`PackageSource`**:
  - `Official(String)` — repo name (`core`, `extra`, `multilib`, etc.)
  - `Aur`
- **`PackageSummary`**:
  - `name: String`
  - `version: String`
  - `description: String`
  - `source: PackageSource`
  - `installed: bool`
  - `installed_version: Option<String>`
  - `votes: Option<u32>` (AUR only)
  - `popularity: Option<f64>` (AUR only)
  - `out_of_date: Option<i64>` (AUR unix timestamp)
- **`PackageDetail`**:
  - `summary: PackageSummary`
  - `package_base: Option<String>` (needed for AUR `PKGBUILD` URL)
  - `url: Option<String>`
  - `maintainer: Option<String>`
  - `licenses: Vec<String>`
  - `depends: Vec<String>`
  - `make_depends: Vec<String>`
  - `opt_depends: Vec<String>`
  - `installed_size: Option<String>`
  - `download_size: Option<String>`
- **`UpdateItem`**:
  - `name: String`
  - `old_version: String`
  - `new_version: String`
  - `source: PackageSource`
- **`TaskKind`**:
  - `Install { name: String, source: PackageSource }`
  - `Remove { name: String }`
  - `UpdateAll`
  - `UpdatePackage { name: String, source: PackageSource }`
- **`TaskEvent`**:
  - `Started { label: String }`
  - `LogLine(String)`
  - `Finished { label: String, success: bool, message: String }`
  - `QueueUpdated { pending: usize }`

---

## 4. Backend Modules (`src/backend/`)

### 4.1 `backend/pacman.rs`
Executes `pacman` with `env("LC_ALL", "C")` to ensure stable English output regardless of user locale:
- `search_official(query: &str) -> Result<Vec<PackageSummary>>`: runs `pacman -Ss -- <query>`, parses two-line repo/name/version/installed + indented description records.
- `list_installed(filter: InstalledFilter) -> Result<Vec<PackageSummary>>`:
  - `All`: `pacman -Qs`
  - `Explicit`: `pacman -Qe` + descriptions via `pacman -Qs`
  - `Foreign` (AUR): `pacman -Qm` + descriptions via `pacman -Qs`
- `get_official_detail(name: &str, installed: bool) -> Result<PackageDetail>`: runs `pacman -Qi -- <name>` (if installed) or `pacman -Si -- <name>` and parses `Key : Value` fields including multi-line continuation values.
- `check_official_updates() -> Result<Vec<UpdateItem>>`: runs `pacman -Qu` (note: exit code `1` with empty stdout means "no updates", not an error).
- `installed_versions_map() -> Result<HashMap<String, String>>`: runs `pacman -Q` to cross-reference installed status on search results quickly.

All parsing functions are pure (`pub fn parse_*(stdout: &str) -> ...`) so they are thoroughly unit-testable without invoking `pacman`.

### 4.2 `backend/aur.rs`
Uses a shared `reqwest::Client` with a 10-second timeout and User-Agent `aur-store/0.1`:
- `search_aur(query: &str) -> Result<Vec<PackageSummary>>`:
  - `GET https://aur.archlinux.org/rpc/v5/search/{urlencoded_query}`
  - Rejects queries shorter than 2 characters client-side (matching AUR RPC rules).
  - Sorts results by popularity descending (default) and annotates `installed` status using the local map.
- `get_aur_detail(name: &str) -> Result<PackageDetail>`:
  - `GET https://aur.archlinux.org/rpc/v5/info?arg[]={name}`
- `check_aur_updates(foreign_pkgs: &[(String, String)]) -> Result<Vec<UpdateItem>>`:
  - Batches `pacman -Qm` package names (chunks of 100) into `GET https://aur.archlinux.org/rpc/v5/info?arg[]=...`
  - Compares versions using `vercmp` (Arch's official version comparator utility shipped with `pacman`, returning `-1` when `local < remote`).
- `fetch_pkgbuild(package_base: &str) -> Result<String>`:
  - `GET https://aur.archlinux.org/cgit/aur.git/plain/PKGBUILD?h={package_base}`

### 4.3 `backend/runner.rs`
Manages a **single-worker sequential queue** (`tokio::sync::mpsc`) for mutating operations:
- Pre-flight check: verifies `/var/lib/pacman/db.lck` does not exist before launching; if locked, emits a clear failure event without corrupting state.
- **Command construction:**
  - `Install` (Official): `pkexec pacman -S --noconfirm --needed -- <name>`
  - `Remove`: `pkexec pacman -Rns --noconfirm -- <name>`
  - `UpdateAll`:
    - If `paru` is available: `paru -Syu --noconfirm --sudo pkexec --skipreview`
    - Else if `yay` is available: `yay -Syu --noconfirm --sudo pkexec --answerdiff None --answerclean None`
    - Else: `pkexec pacman -Syu --noconfirm`
  - `Install` / `UpdatePackage` (AUR):
    - If `paru` is available: `paru -S --noconfirm --sudo pkexec --skipreview -- <name>`
    - Else if `yay` is available: `yay -S --noconfirm --sudo pkexec --answerdiff None --answerclean None -- <name>`
    - Else fallback: `git clone --depth 1 https://aur.archlinux.org/<name>.git <tmp>` followed by `makepkg -si --noconfirm` (with `PACMAN_AUTH=pkexec` / `SUDO=pkexec`).
- **Live streaming & Cancellation:**
  - Spawns child process with piped `stdout` and `stderr`, merging both streams line-by-line into `TaskEvent::LogLine`.
  - Holds an active cancellation signal (`tokio::sync::oneshot`) that sends `SIGTERM` to the child process when the user clicks **Cancel**.
  - On completion, notifies the UI to refresh installed packages and updates list.

---

## 5. UI Layer (`src/ui/`)

Built with `gtk4` + `libadwaita` (`adw::Application`, `adw::ApplicationWindow`):

1. **`window.rs` — Main Window Shell:**
   - `adw::HeaderBar` with `adw::ViewSwitcher` (`Search`, `Installed`, `Updates` with badge count when updates > 0).
   - `adw::ToastOverlay` wrapping the main vertical box:
     - Top: `adw::ViewStack` switching between the 3 pages.
     - Right/Split pane: `adw::NavigationSplitView` (or side-by-side `gtk::Paned` on Search/Installed pages) showing the list on the left and `DetailPane` on the right.
     - Bottom: `TaskDrawer` (`gtk::Revealer` + header bar with toggle chevron, `gtk::ProgressBar` pulsing while running, **Cancel** button, and scrollable monospace `gtk::TextView`).

2. **`search_page.rs` — Search & Filter:**
   - `gtk::SearchEntry` with 300ms debounce timer.
   - Source filter toggle buttons: `All` | `Official` | `AUR`.
   - Runs official and AUR queries concurrently (`tokio::join!`); if AUR fails, still displays Official results and shows a non-blocking toast.
   - `gtk::ListBox` of package rows showing name, version, source pill (`AUR` purple / `extra`/`core` blue), description, votes (`★`), and `Installed` green badge.

3. **`installed_page.rs` — Installed Packages:**
   - Filter toggle buttons: `All` | `Explicit` | `AUR`.
   - Instant client-side filter entry by package name/description.
   - Clicking a row loads its `PackageDetail` into `DetailPane`.

4. **`updates_page.rs` — System & AUR Updates:**
   - Top action bar with **Check for Updates** and **Update All** buttons.
   - List of `UpdateItem` rows showing `name`, source badge, `old_version → new_version`, and individual **Update** button.
   - Empty state (`adw::StatusPage`) when system is up to date.

5. **`detail_pane.rs` — Package Detail & PKGBUILD Viewer:**
   - Header with package monogram icon, name, version + source subtitle, primary action button (**Install** / **Remove** / **Update**), and **View PKGBUILD** button (visible for AUR packages).
   - Out-of-date warning banner (`adw::Banner`) if `out_of_date` is set.
   - `adw::PreferencesGroup` boxed-list rows for Description, Maintainer, License, URL (clickable), Votes/Popularity (AUR), Size, Dependencies, Optional Dependencies.
   - Collapsible or inline monospace `PKGBUILD` viewer (`gtk::TextView` inside `gtk::ScrolledWindow`) loaded on demand when clicking **View PKGBUILD**.

6. **`task_drawer.rs` — Live Operation Log:**
   - Auto-expands when a task starts; user can collapse/expand anytime.
   - Auto-scrolls to the latest log line.
   - Disables conflicting buttons or queues tasks cleanly.

---

## 6. Error Handling & Edge Cases

- **AUR RPC unreachable / rate-limited / timeout:** Degrade gracefully — official search and installed management continue working; display a clear `AdwToast` error.
- **Pacman DB locked (`/var/lib/pacman/db.lck`):** Detect before running write commands and inform the user clearly.
- **User cancels `pkexec` authentication dialog:** `pkexec` exits with code `126` or `127`; surface a clean "Authentication cancelled" toast rather than a cryptic failure.
- **Empty / short AUR search (< 2 chars):** Skip AUR RPC call cleanly without error; still allow official search.
- **Large outputs:** Cap in-memory log buffer in `TaskDrawer` (e.g., last 2,000 lines) to keep RAM usage low during large AUR builds.

---

## 7. Testing Strategy

- **Unit Tests (`cargo test`):**
  - `pacman.rs`: Parse fixtures for `pacman -Ss`, `pacman -Qs`, `pacman -Si`, `pacman -Qi`, `pacman -Qu`, and `pacman -Q` (including multi-line descriptions, `[installed: ...]` markers, and empty outputs).
  - `aur.rs`: Deserialize AUR RPC v5 JSON fixtures (search results, info responses, out-of-date timestamps, error responses) and verify version update filtering.
  - `runner.rs`: Verify command-line argument assembly for Official vs AUR (`paru`, `yay`, fallback) and lock-file detection.
- **Verification:**
  - `cargo test` passes with zero failures.
  - `cargo build` succeeds cleanly with zero warnings.
  - Manual/smoke launch test on Arch Linux verifying Search, Installed, Updates, Detail + PKGBUILD preview, and UI responsiveness.
