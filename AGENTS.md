# AGENTS.md

Instructions for AI coding assistants working in **nextgenware-movie-db**.

## Project Overview

**NextGenWare Movie DB** is a local desktop movie library manager written in **Rust (Edition 2024)** using **egui / eframe (`0.31`)** and **SQLite (`rusqlite` with `bundled`)**.

It indexes local `.mp4`, `.avi`, and `.mkv` files from user-selected folders, generates/caches thumbnails, watches folders for filesystem changes, and lets users search, filter, sort, track watched status, edit metadata, and open/reveal files in the OS file manager.

## Repository Layout

- `Cargo.toml` — Crate manifest, dependencies, `[profile.dev]` low-memory debug settings, and `[lints.clippy]`.
- `.cargo/config.toml` — Windows linker configuration (`rust-lld.exe`).
- `assets/icon.png` — Application window icon embedded at compile time.
- `src/main.rs` — `eframe` window setup (`1280x820`, min `900x600`) and entry point.
- `src/app.rs` — `MovieDbApp` (`eframe::App`), UI state, top action bar, movie card grid, modals (Watched Folders, Movie Details), status bar, and background scan polling.
- `src/db.rs` — SQLite schema and queries (`movies.db` stored in OS local app data directory).
- `src/scanner.rs` — Recursive media scanning (`walkdir`), `LibraryWatcher` (`notify`), and debounced background watcher thread (`std::sync::mpsc` + `egui::Context::request_repaint`).
- `src/thumbnail.rs` — Thumbnail extraction/caching (`thumbnails/` in local app data directory).
- `src/parser.rs` — Filename parser extracting movie title and optional release year.
- `src/models.rs` — Core domain types (`Movie`, `WatchedDirectory`, `MovieQuery`, `SortField`, `SortDirection`, `ScanSummary`).
- `src/error.rs` — Unified `AppError` enum (`thiserror`).
- `src/util.rs` — File size/date formatting, `file://` URI helper, OS open/reveal helpers, and icon loader.

## Build & Verification Commands

```powershell
# Type-check and compile debug build
cargo build

# Run the desktop application
cargo run

# Run linter
cargo clippy

# Run unit tests
cargo test

# Build optimized release binary
cargo build --release
```

## Coding & Architecture Guidelines

1. **Keep the UI thread non-blocking**: Never run `scan_all_directories` or thumbnail generation directly inside `eframe::App::update`. Spawn a `std::thread`, send results over `std::sync::mpsc`, and call `ctx.request_repaint()`.
2. **Respect Clippy & Compiler Lints**: `Cargo.toml` sets `correctness = "deny"` and `suspicious/style/complexity/perf = "warn"`. Use explicit `f32` literals (e.g., `1.0_f32`) for `egui` APIs to avoid `float_literal_f32_fallback` warnings.
3. **Platform Gating**: Keep Windows-specific Win32/Shell/GDI code behind `#[cfg(target_os = "windows")]` or `#[cfg(windows)]`.
4. **Error Handling**: Return `Result<_, AppError>` in backend modules and surface user-facing errors in `status_message` in `MovieDbApp` rather than panicking on runtime I/O or user actions.
5. **UI Modularity**: When adding new panels or modals, keep rendering functions small and focused in `src/app.rs` (or split into `src/ui/` submodules if `app.rs` grows large).
6. **Git Hygiene**: Do not commit `target/`, local `.db` files, or generated thumbnails.
7. **Project Rules (`rules.md`)**: Always follow the rules in `rules.md` — in particular, after successful changes, stage and commit them separately.
