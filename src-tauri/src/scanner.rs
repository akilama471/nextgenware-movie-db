use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher};
use tauri::{AppHandle, Emitter};
use tokio::sync::mpsc;
use walkdir::WalkDir;

use crate::db::{Database, ScannedMedia};
use crate::error::AppError;
use crate::models::{SUPPORTED_EXTENSIONS, ScanSummary};
use crate::parser::parse_movie_filename;
use crate::thumbnail::generate_thumbnail;

/// Checks if a path has a supported movie extension (`mp4`, `avi`, `mkv`).
#[must_use]
pub fn is_supported_media(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            SUPPORTED_EXTENSIONS
                .iter()
                .any(|supported| ext.eq_ignore_ascii_case(supported))
        })
}

/// Recursively scans a single directory for supported movie files.
#[must_use]
pub fn scan_directory(dir_path: &str) -> Vec<ScannedMedia> {
    let root = Path::new(dir_path);
    if !root.is_dir() {
        return Vec::new();
    }

    let mut results = Vec::new();
    for entry in WalkDir::new(root)
        .follow_links(false)
        .into_iter()
        .filter_map(Result::ok)
    {
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        if !is_supported_media(path) {
            continue;
        }

        let Some(file_name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let extension = path
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .unwrap_or_default();

        let (file_size, added_at) = match entry.metadata() {
            Ok(meta) => {
                let size = i64::try_from(meta.len()).unwrap_or(i64::MAX);
                let ts = meta
                    .created()
                    .or_else(|_| meta.modified())
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_secs() as i64)
                    .unwrap_or_else(now_unix);
                (size, ts)
            }
            Err(_) => (0, now_unix()),
        };

        let (title, year) = parse_movie_filename(file_name);
        results.push(ScannedMedia {
            title,
            year,
            file_name: file_name.to_string(),
            file_path: path.to_string_lossy().into_owned(),
            directory_path: dir_path.to_string(),
            extension,
            file_size,
            added_at,
        });
    }

    results
}

/// Scans all watched directories, updates SQLite, and generates missing thumbnails.
pub fn scan_all_directories(
    db: &Database,
    thumbnails_dir: &Path,
) -> Result<ScanSummary, AppError> {
    let dirs = db.list_directories()?;
    let mut summary = ScanSummary {
        scanned_dirs: dirs.len(),
        total_found: 0,
        newly_added: 0,
        removed_missing: 0,
        thumbnails_generated: 0,
    };

    for dir in &dirs {
        let found = scan_directory(&dir.path);
        summary.total_found += found.len();
        let (added, removed) = db.upsert_scanned_movies(&dir.path, &found)?;
        summary.newly_added += added;
        summary.removed_missing += removed;
    }

    let missing = db.list_movies_missing_thumbnails()?;
    for (movie_id, file_path) in missing {
        if let Ok(Some(thumb)) = generate_thumbnail(Path::new(&file_path), thumbnails_dir) {
            db.update_thumbnail_path(movie_id, &thumb.to_string_lossy())?;
            summary.thumbnails_generated += 1;
        }
    }

    Ok(summary)
}

/// Watches configured directories for filesystem changes and triggers debounced rescans.
pub struct LibraryWatcher {
    watcher: Mutex<RecommendedWatcher>,
    watched_paths: Mutex<HashSet<PathBuf>>,
}

impl LibraryWatcher {
    /// Creates a new filesystem watcher that sends change notifications on `tx`.
    pub fn new(tx: mpsc::Sender<()>) -> Result<Self, AppError> {
        let watcher = notify::recommended_watcher(move |res: Result<Event, notify::Error>| {
            if let Ok(event) = res {
                let relevant = event.paths.iter().any(|p| p.is_dir() || is_supported_media(p));
                if relevant || event.paths.is_empty() {
                    let _ = tx.try_send(());
                }
            }
        })?;

        Ok(Self {
            watcher: Mutex::new(watcher),
            watched_paths: Mutex::new(HashSet::new()),
        })
    }

    /// Synchronizes the set of watched filesystem paths with `dirs`.
    pub fn sync_watches(&self, dirs: &[String]) {
        let desired: HashSet<PathBuf> = dirs
            .iter()
            .map(PathBuf::from)
            .filter(|p| p.is_dir())
            .collect();

        let mut current = self
            .watched_paths
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut watcher = self
            .watcher
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);

        for old in current.difference(&desired) {
            let _ = watcher.unwatch(old);
        }
        for new_path in desired.difference(&current) {
            let _ = watcher.watch(new_path, RecursiveMode::Recursive);
        }

        *current = desired;
    }
}

/// Spawns a background task that debounces filesystem events and refreshes the library.
pub fn spawn_watcher_loop(
    app: AppHandle,
    db: Arc<Database>,
    thumbnails_dir: PathBuf,
    mut rx: mpsc::Receiver<()>,
) {
    tauri::async_runtime::spawn(async move {
        while rx.recv().await.is_some() {
            tokio::time::sleep(Duration::from_millis(800)).await;
            while rx.try_recv().is_ok() {}

            let db_clone = Arc::clone(&db);
            let thumbs = thumbnails_dir.clone();
            let result =
                tokio::task::spawn_blocking(move || scan_all_directories(&db_clone, &thumbs)).await;

            if let Ok(Ok(summary)) = result {
                let _ = app.emit("library-updated", summary);
            }
        }
    });
}

fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}
