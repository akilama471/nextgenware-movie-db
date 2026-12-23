use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher};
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

/// Progressive events emitted during a background library scan.
#[derive(Debug, Clone)]
pub enum ScanProgress {
    /// Phase 1 complete: all movies are indexed in SQLite and ready to display immediately.
    Indexed(ScanSummary),
    /// Phase 2 progress: a batch of missing thumbnails was generated.
    ThumbnailsUpdated { generated: usize, total: usize },
    /// Phase 2 complete: scanning and thumbnail generation finished.
    Completed(ScanSummary),
    /// An error occurred during scanning.
    Error(String),
}

/// Scans all watched directories in two phases:
/// 1. Fast file index + SQLite upsert, emitting `ScanProgress::Indexed` immediately.
/// 2. Parallel thumbnail generation, emitting `ScanProgress::ThumbnailsUpdated` batches.
pub fn scan_all_directories_progressive<F>(
    db: &Database,
    thumbnails_dir: &Path,
    on_event: F,
) where
    F: Fn(ScanProgress) + Sync,
{
    let dirs = match db.list_directories() {
        Ok(d) => d,
        Err(err) => {
            on_event(ScanProgress::Error(err.to_string()));
            return;
        }
    };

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
        match db.upsert_scanned_movies(&dir.path, &found) {
            Ok((added, removed)) => {
                summary.newly_added += added;
                summary.removed_missing += removed;
            }
            Err(err) => {
                on_event(ScanProgress::Error(err.to_string()));
                return;
            }
        }
    }

    on_event(ScanProgress::Indexed(summary.clone()));

    let missing = match db.list_movies_missing_thumbnails() {
        Ok(m) => m,
        Err(err) => {
            on_event(ScanProgress::Error(err.to_string()));
            return;
        }
    };

    if missing.is_empty() {
        on_event(ScanProgress::Completed(summary));
        return;
    }

    if let Err(err) = std::fs::create_dir_all(thumbnails_dir) {
        on_event(ScanProgress::Error(err.to_string()));
        return;
    }

    let total = missing.len();
    let next_idx = AtomicUsize::new(0);
    let generated_count = AtomicUsize::new(0);
    let processed_count = AtomicUsize::new(0);

    let worker_count = std::thread::available_parallelism()
        .map(|n| n.get().clamp(2, 4))
        .unwrap_or(2)
        .min(total);

    std::thread::scope(|scope| {
        for _ in 0..worker_count {
            scope.spawn(|| {
                loop {
                    let idx = next_idx.fetch_add(1, Ordering::Relaxed);
                    if idx >= total {
                        break;
                    }
                    let (movie_id, ref file_path) = missing[idx];
                    if let Ok(Some(thumb)) = generate_thumbnail(Path::new(file_path), thumbnails_dir)
                        && db
                            .update_thumbnail_path(movie_id, &thumb.to_string_lossy())
                            .is_ok()
                    {
                        generated_count.fetch_add(1, Ordering::Relaxed);
                    }

                    let done = processed_count.fetch_add(1, Ordering::Relaxed) + 1;
                    if done.is_multiple_of(6) || done == total {
                        on_event(ScanProgress::ThumbnailsUpdated {
                            generated: generated_count.load(Ordering::Relaxed),
                            total,
                        });
                    }
                }
            });
        }
    });

    summary.thumbnails_generated = generated_count.load(Ordering::Relaxed);
    on_event(ScanProgress::Completed(summary));
}

/// Watches configured directories for filesystem changes and triggers debounced rescans.
pub struct LibraryWatcher {
    watcher: Mutex<RecommendedWatcher>,
    watched_paths: Mutex<HashSet<PathBuf>>,
}

impl LibraryWatcher {
    /// Creates a new filesystem watcher that sends change notifications on `tx`.
    pub fn new(tx: mpsc::SyncSender<()>) -> Result<Self, AppError> {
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

/// Spawns a background thread that debounces filesystem events and notifies the UI.
pub fn spawn_watcher_loop(
    db: Arc<Database>,
    thumbnails_dir: PathBuf,
    rx: mpsc::Receiver<()>,
    result_tx: mpsc::Sender<ScanProgress>,
    repaint_ctx: eframe::egui::Context,
) {
    std::thread::spawn(move || {
        while rx.recv().is_ok() {
            std::thread::sleep(Duration::from_millis(800));
            while rx.try_recv().is_ok() {}

            scan_all_directories_progressive(&db, &thumbnails_dir, |event| {
                let _ = result_tx.send(event);
                repaint_ctx.request_repaint();
            });
        }
    });
}

fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_supported_media_extensions_case_insensitively() {
        assert!(is_supported_media(Path::new("movie.mp4")));
        assert!(is_supported_media(Path::new("Movie.MKV")));
        assert!(is_supported_media(Path::new("clip.Avi")));
        assert!(!is_supported_media(Path::new("notes.txt")));
        assert!(!is_supported_media(Path::new("poster.png")));
        assert!(!is_supported_media(Path::new("no_extension")));
    }

    #[test]
    fn scans_only_supported_media_in_directory() {
        let temp_root = std::env::temp_dir().join(format!(
            "moviedb_scan_test_{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let sub = temp_root.join("nested");
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::write(temp_root.join("Inception.2010.mkv"), b"fake").unwrap();
        std::fs::write(sub.join("Matrix (1999).mp4"), b"fake").unwrap();
        std::fs::write(temp_root.join("readme.txt"), b"ignore").unwrap();

        let scanned = scan_directory(&temp_root.to_string_lossy());
        assert_eq!(scanned.len(), 2);
        assert!(scanned.iter().any(|m| m.title == "Inception" && m.year == Some(2010)));
        assert!(scanned.iter().any(|m| m.title == "Matrix" && m.year == Some(1999)));

        let _ = std::fs::remove_dir_all(&temp_root);
    }
}
