# NextGenWare Movie DB

A fast, offline-first local desktop movie library manager built with **Rust** and **egui (`eframe`)**, backed by **SQLite**.

## Features

- **Folder & Individual File Support**
  - **Add Movie Folder**: Recursively scans folders for `.mp4`, `.avi`, and `.mkv` files.
  - **Add Individual Movie**: Select a single video file, extract file/container metadata, auto-fill **Movie Name** and **Year** from the filename, and edit **Movie Name**, **Year**, and **Country** before saving.
- **Fast Two-Phase Background Scanning**
  - Indexes movies into SQLite immediately so large libraries (100+ movies) appear right away.
  - Generates and caches thumbnails in parallel background workers without blocking the UI.
- **Live Filesystem Watching**
  - Automatically detects added, moved, or removed movie files in watched folders via `notify`.
- **Search, Filter & Sort**
  - Search by title, filename, or country.
  - Filter by format (`ALL`, `MP4`, `AVI`, `MKV`) or `Watched` status.
  - Sort by `Name` or `Added Date` (ascending/descending).
- **Library Management & Playback**
  - Virtualized poster/thumbnail grid (`show_rows`) for smooth scrolling.
  - Double-click or click **Play** to open in your OS default media player.
  - Reveal movie files in Explorer / file manager.
  - Edit movie metadata (title, year, country, notes) and toggle watched status.

## Tech Stack

- **Language**: Rust (Edition 2024)
- **GUI**: `eframe` / `egui` (`0.31`) + `egui_extras`
- **Database**: SQLite via `rusqlite` (`bundled`)
- **File Watching & Scanning**: `notify`, `walkdir`
- **Dialogs & OS Integration**: `rfd`, `open`, `windows` (Shell/GDI thumbnail extraction)
- **Image Processing**: `image`

## Prerequisites

- **Rust toolchain** (`rustup` / `cargo`, Rust 2024 edition)
- **Windows**: Visual Studio C++ Build Tools (*Desktop development with C++*)
- *(Optional)* `ffprobe` on `PATH` for best-effort embedded container tag extraction when adding individual movies

## Build & Run

```powershell
# Run in debug mode
cargo run

# Type-check and lint
cargo clippy

# Run unit tests
cargo test

# Build optimized release binary
cargo build --release
```

## Project Structure

```text
├── assets/
│   └── icon.png          # Application window icon
├── src/
│   ├── main.rs           # eframe window setup and entry point
│   ├── ui/               # egui UI modules (top bar, movie grid, modals, status bar)
│   ├── db.rs             # SQLite schema, migrations, and queries
│   ├── scanner.rs        # Directory scanning, single-file extraction, and file watcher
│   ├── thumbnail.rs      # Thumbnail extraction and PNG caching
│   ├── parser.rs         # Movie title & release year filename parser
│   ├── models.rs         # Core domain structs and query types
│   ├── error.rs          # Unified AppError type
│   └── util.rs           # Formatting, file URI, and OS open/reveal helpers
├── Cargo.toml
├── AGENTS.md
├── rules.md
└── LICENSE
```

## License

Licensed under the [GNU General Public License v3.0](LICENSE).
