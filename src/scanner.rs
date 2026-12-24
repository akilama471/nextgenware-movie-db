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
    SingleThumbnailReady { title: String },
    TmdbProgress { synced: usize, total: usize },
    TmdbCompleted { matched: usize, total: usize },
    FileValidationProgress { checked: usize, total: usize, missing: usize },
    FileValidationCompleted { total: usize, missing: usize },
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

/// Metadata extracted from a single selected movie file.
#[derive(Debug, Clone)]
pub struct ExtractedMovieMetadata {
    pub title: String,
    pub year: Option<i32>,
    pub country: String,
    pub file_name: String,
    pub file_path: String,
    pub directory_path: String,
    pub extension: String,
    pub file_size: i64,
    pub added_at: i64,
}

/// Extracts filename, filesystem, and best-effort container metadata from a single movie file.
pub fn extract_movie_metadata(path: &Path) -> Result<ExtractedMovieMetadata, AppError> {
    if !path.is_file() {
        return Err(AppError::InvalidInput(
            "selected path is not a valid file".to_string(),
        ));
    }
    if !is_supported_media(path) {
        return Err(AppError::InvalidInput(
            "unsupported file format (expected .mp4, .avi, or .mkv)".to_string(),
        ));
    }

    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| AppError::InvalidInput("invalid filename".to_string()))?
        .to_string();

    let extension = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();

    let directory_path = path
        .parent()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();

    let meta = std::fs::metadata(path)?;
    let file_size = i64::try_from(meta.len()).unwrap_or(i64::MAX);
    let added_at = meta
        .created()
        .or_else(|_| meta.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or_else(now_unix);

    let (mut title, mut year) = parse_movie_filename(&file_name);

    // Best-effort embedded tag check via ffprobe if available on PATH.
    if year.is_none()
        && let Some((tag_title, tag_year)) = probe_embedded_tags(path)
    {
        if title.trim().is_empty()
            && let Some(t) = tag_title
        {
            title = t;
        }
        year = tag_year;
    }

    Ok(ExtractedMovieMetadata {
        title,
        year,
        country: String::new(),
        file_name,
        file_path: path.to_string_lossy().into_owned(),
        directory_path,
        extension,
        file_size,
        added_at,
    })
}

/// Spawns a non-blocking background job that checks whether all indexed movie files exist on disk.
pub fn spawn_file_validation_job(
    db: Arc<Database>,
    tx: mpsc::Sender<ScanProgress>,
    repaint_ctx: eframe::egui::Context,
) {
    std::thread::spawn(move || {
        let entries = match db.list_all_movie_paths() {
            Ok(list) => list,
            Err(err) => {
                let _ = tx.send(ScanProgress::Error(err.to_string()));
                repaint_ctx.request_repaint();
                return;
            }
        };

        let total = entries.len();
        let mut missing_count = 0usize;
        let mut changes = Vec::new();

        for (idx, (movie_id, file_path, was_missing)) in entries.into_iter().enumerate() {
            let is_missing = !Path::new(&file_path).is_file();
            if is_missing {
                missing_count += 1;
            }
            if is_missing != was_missing {
                changes.push((movie_id, is_missing));
            }

            let checked = idx + 1;
            if checked.is_multiple_of(25) || checked == total {
                let _ = tx.send(ScanProgress::FileValidationProgress {
                    checked,
                    total,
                    missing: missing_count,
                });
                repaint_ctx.request_repaint();
            }
        }

        if let Err(err) = db.update_missing_statuses(&changes) {
            let _ = tx.send(ScanProgress::Error(err.to_string()));
            repaint_ctx.request_repaint();
            return;
        }

        let _ = tx.send(ScanProgress::FileValidationCompleted {
            total,
            missing: missing_count,
        });
        repaint_ctx.request_repaint();
    });
}

/// Generates a thumbnail for a single newly added movie on a background thread.
pub fn spawn_single_thumbnail_job(
    db: Arc<Database>,
    movie_id: i64,
    title: String,
    file_path: PathBuf,
    thumbnails_dir: PathBuf,
    tx: mpsc::Sender<ScanProgress>,
    repaint_ctx: eframe::egui::Context,
) {
    std::thread::spawn(move || {
        if let Ok(Some(thumb)) = generate_thumbnail(&file_path, &thumbnails_dir)
            && db
                .update_thumbnail_path(movie_id, &thumb.to_string_lossy())
                .is_ok()
        {
            let _ = tx.send(ScanProgress::SingleThumbnailReady { title });
            repaint_ctx.request_repaint();
        }
    });
}

fn probe_embedded_tags(path: &Path) -> Option<(Option<String>, Option<i32>)> {
    let output = std::process::Command::new("ffprobe")
        .args([
            "-v",
            "quiet",
            "-show_entries",
            "format_tags=title,date,year",
            "-of",
            "default=noprint_wrappers=1",
        ])
        .arg(path)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let mut tag_title = None;
    let mut tag_year = None;
    for line in text.lines() {
        if let Some(val) = line.strip_prefix("TAG:title=") {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                tag_title = Some(trimmed.to_string());
            }
        } else if let Some(val) = line
            .strip_prefix("TAG:date=")
            .or_else(|| line.strip_prefix("TAG:year="))
            && let Some(year_str) = val.trim().get(..4)
            && let Ok(y) = year_str.parse::<i32>()
            && (1888..=2099).contains(&y)
        {
            tag_year = Some(y);
        }
    }
    Some((tag_title, tag_year))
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

    #[test]
    fn extracts_metadata_and_autofills_title_from_filename() {
        let temp_root = std::env::temp_dir().join(format!(
            "moviedb_extract_test_{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&temp_root).unwrap();
        let movie_file = temp_root.join("Interstellar.2014.1080p.mkv");
        std::fs::write(&movie_file, b"video-bytes").unwrap();

        let meta = extract_movie_metadata(&movie_file).unwrap();
        assert_eq!(meta.title, "Interstellar");
        assert_eq!(meta.year, Some(2014));
        assert_eq!(meta.extension, "mkv");
        assert_eq!(meta.file_size, 11);
        assert!(meta.country.is_empty());

        let invalid_file = temp_root.join("notes.txt");
        std::fs::write(&invalid_file, b"text").unwrap();
        assert!(extract_movie_metadata(&invalid_file).is_err());

        let _ = std::fs::remove_dir_all(&temp_root);
    }
}
