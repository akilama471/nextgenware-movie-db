mod config_window;
mod modals;
mod movie_card;
mod status_bar;
mod tmdb_search;
mod top_bar;

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Arc, mpsc};

use eframe::egui;

use crate::db::Database;
use crate::duplicates::{DuplicateGroup, duplicate_id_set, group_library_duplicates};
use crate::error::AppError;
use crate::models::{
    Collection, Movie, MovieQuery, SUPPORTED_EXTENSIONS, SortDirection, SortField, WatchedDirectory,
};
use crate::scanner::{
    LibraryWatcher, ScanProgress, extract_movie_metadata, scan_all_directories_progressive,
    spawn_file_validation_job, spawn_watcher_loop,
};
use crate::tmdb::{MovieSearchResult, spawn_tmdb_batch_sync, spawn_tmdb_search};
use config_window::ConfigWindowState;
use modals::{AddMovieDraft, DetailDraft};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ExtensionFilter {
    All,
    Mp4,
    Avi,
    Mkv,
}

impl ExtensionFilter {
    pub(super) const ALL: [Self; 4] = [Self::All, Self::Mp4, Self::Avi, Self::Mkv];

    pub(super) const fn label(self) -> &'static str {
        match self {
            Self::All => "ALL",
            Self::Mp4 => "MP4",
            Self::Avi => "AVI",
            Self::Mkv => "MKV",
        }
    }

    fn as_query_str(self) -> Option<String> {
        match self {
            Self::All => None,
            Self::Mp4 => Some("mp4".to_string()),
            Self::Avi => Some("avi".to_string()),
            Self::Mkv => Some("mkv".to_string()),
        }
    }
}

/// Main eframe application state for NextGenWare Movie DB.
pub struct MovieDbApp {
    pub(super) db: Arc<Database>,
    pub(super) thumbnails_dir: PathBuf,
    pub(super) posters_dir: PathBuf,
    pub(super) db_path: PathBuf,
    watcher: LibraryWatcher,

    scan_rx: mpsc::Receiver<ScanProgress>,
    pub(super) scan_tx: mpsc::Sender<ScanProgress>,
    tmdb_search_rx: mpsc::Receiver<Result<Vec<MovieSearchResult>, String>>,
    pub(super) tmdb_search_tx: mpsc::Sender<Result<Vec<MovieSearchResult>, String>>,

    pub(super) movies: Vec<Movie>,
    pub(super) all_movies: Vec<Movie>,
    pub(super) duplicate_groups: Vec<DuplicateGroup>,
    pub(super) duplicate_movie_ids: HashSet<i64>,
    pub(super) missing_count: usize,
    pub(super) directories: Vec<WatchedDirectory>,
    pub(super) collections: Vec<Collection>,

    pub(super) search: String,
    pub(super) sort_by: SortField,
    pub(super) sort_dir: SortDirection,
    pub(super) extension_filter: ExtensionFilter,
    pub(super) watched_only: bool,
    pub(super) show_duplicates_only: bool,
    pub(super) show_missing_only: bool,

    pub(super) is_scanning: bool,
    pub(super) is_syncing_tmdb: bool,
    pub(super) is_validating_files: bool,
    pub(super) status_message: String,
    pub(super) show_folders_modal: bool,
    pub(in crate::ui) config_window: ConfigWindowState,
    pub(in crate::ui) add_movie_draft: Option<AddMovieDraft>,
    pub(in crate::ui) detail_draft: Option<DetailDraft>,
}

impl MovieDbApp {
    /// Initializes the database, filesystem watcher, and startup scan.
    pub fn new(cc: &eframe::CreationContext<'_>) -> Result<Self, AppError> {
        egui_extras::install_image_loaders(&cc.egui_ctx);
        apply_dark_theme(&cc.egui_ctx);

        let app_data_dir = dirs::data_local_dir()
            .or_else(dirs::data_dir)
            .unwrap_or_else(|| PathBuf::from("."))
            .join("nextgenware-movie-db");
        let db_path = app_data_dir.join("movies.db");
        let thumbnails_dir = app_data_dir.join("thumbnails");
        let posters_dir = app_data_dir.join("posters");

        let db = Arc::new(Database::open(&db_path)?);

        let (watch_tx, watch_rx) = mpsc::sync_channel(16);
        let (scan_tx, scan_rx) = mpsc::channel();
        let (tmdb_search_tx, tmdb_search_rx) = mpsc::channel();

        let watcher = LibraryWatcher::new(watch_tx)?;
        let initial_dirs: Vec<String> = db
            .list_directories()?
            .into_iter()
            .map(|d| d.path)
            .collect();
        watcher.sync_watches(&initial_dirs);

        spawn_watcher_loop(
            Arc::clone(&db),
            thumbnails_dir.clone(),
            watch_rx,
            scan_tx.clone(),
            cc.egui_ctx.clone(),
        );

        let mut app = Self {
            db,
            thumbnails_dir,
            posters_dir,
            db_path,
            watcher,
            scan_rx,
            scan_tx,
            tmdb_search_rx,
            tmdb_search_tx,
            movies: Vec::new(),
            all_movies: Vec::new(),
            duplicate_groups: Vec::new(),
            duplicate_movie_ids: HashSet::new(),
            missing_count: 0,
            directories: Vec::new(),
            collections: Vec::new(),
            search: String::new(),
            sort_by: SortField::Name,
            sort_dir: SortDirection::Asc,
            extension_filter: ExtensionFilter::All,
            watched_only: false,
            show_duplicates_only: false,
            show_missing_only: false,
            is_scanning: false,
            is_syncing_tmdb: false,
            is_validating_files: false,
            status_message: "Ready".to_string(),
            show_folders_modal: false,
            config_window: ConfigWindowState::default(),
            add_movie_draft: None,
            detail_draft: None,
        };

        app.reload_directories();
        app.reload_collections();
        app.reload_api_key();
        app.reload_movies();
        app.trigger_background_scan(cc.egui_ctx.clone(), "Running startup scan...");
        app.trigger_file_validation(cc.egui_ctx.clone());
        Ok(app)
    }

    pub(super) fn reload_movies(&mut self) {
        if let Ok(all) = self.db.query_movies(&MovieQuery::default()) {
            self.duplicate_groups = group_library_duplicates(&all);
            self.duplicate_movie_ids = duplicate_id_set(&self.duplicate_groups);
            self.missing_count = all.iter().filter(|m| m.is_missing).count();
            self.all_movies = all;
        }
        if self.show_duplicates_only && self.duplicate_groups.is_empty() {
            self.show_duplicates_only = false;
        }
        if self.show_missing_only && self.missing_count == 0 {
            self.show_missing_only = false;
        }

        let query = MovieQuery {
            search: if self.search.trim().is_empty() {
                None
            } else {
                Some(self.search.clone())
            },
            sort_by: self.sort_by,
            sort_dir: self.sort_dir,
            extension_filter: self.extension_filter.as_query_str(),
            watched_only: Some(self.watched_only),
            missing_only: self.show_missing_only.then_some(true),
        };
        match self.db.query_movies(&query) {
            Ok(movies) => self.movies = movies,
            Err(err) => self.status_message = format!("Error loading movies: {err}"),
        }
    }

    pub(super) fn reload_directories(&mut self) {
        match self.db.list_directories() {
            Ok(dirs) => {
                let paths: Vec<String> = dirs.iter().map(|d| d.path.clone()).collect();
                self.watcher.sync_watches(&paths);
                self.directories = dirs;
            }
            Err(err) => self.status_message = format!("Error loading folders: {err}"),
        }
    }

    pub(super) fn trigger_tmdb_sync(&mut self, ctx: egui::Context) {
        if self.is_syncing_tmdb {
            return;
        }
        self.is_syncing_tmdb = true;
        self.status_message = "Matching movies with TMDB...".to_string();
        spawn_tmdb_batch_sync(
            Arc::clone(&self.db),
            self.posters_dir.clone(),
            self.scan_tx.clone(),
            ctx,
        );
    }

    pub(super) fn trigger_file_validation(&mut self, ctx: egui::Context) {
        if self.is_validating_files {
            return;
        }
        self.is_validating_files = true;
        spawn_file_validation_job(Arc::clone(&self.db), self.scan_tx.clone(), ctx);
    }

    pub(super) fn trigger_background_scan(&mut self, ctx: egui::Context, message: &str) {
        if self.is_scanning {
            return;
        }
        self.is_scanning = true;
        self.status_message = message.to_string();

        let db = Arc::clone(&self.db);
        let thumbs = self.thumbnails_dir.clone();
        let tx = self.scan_tx.clone();
        std::thread::spawn(move || {
            scan_all_directories_progressive(&db, &thumbs, |event| {
                let _ = tx.send(event);
                ctx.request_repaint();
            });
        });
    }

    pub(super) fn pick_movie_file_for_add(&mut self, ctx: &egui::Context) {
        let Some(file_path) = rfd::FileDialog::new()
            .set_title("Select Movie File")
            .add_filter("Video Files", &SUPPORTED_EXTENSIONS)
            .pick_file()
        else {
            return;
        };

        match extract_movie_metadata(&file_path) {
            Ok(meta) => {
                let mut draft = AddMovieDraft::from_extracted(meta);
                if !draft.title.trim().is_empty() {
                    draft.tmdb_search.searching = true;
                    spawn_tmdb_search(
                        draft.title.clone(),
                        self.tmdb_search_tx.clone(),
                        ctx.clone(),
                    );
                }
                self.add_movie_draft = Some(draft);
            }
            Err(err) => {
                self.status_message = format!("Could not read movie file: {err}");
            }
        }
    }

    pub(super) fn add_folder_via_dialog(&mut self, ctx: &egui::Context) {
        let Some(folder) = rfd::FileDialog::new()
            .set_title("Select Movie Folder to Watch")
            .pick_folder()
        else {
            return;
        };

        let path_str = folder.to_string_lossy().into_owned();
        match self.db.add_directory(&path_str) {
            Ok(_) => {
                self.reload_directories();
                self.trigger_background_scan(ctx.clone(), &format!("Scanning {path_str}..."));
            }
            Err(err) => {
                self.status_message = format!("Failed to add folder: {err}");
            }
        }
    }

    pub(super) fn remove_folder(&mut self, id: i64) {
        match self.db.remove_directory(id) {
            Ok(()) => {
                self.reload_directories();
                self.reload_movies();
                self.status_message = "Removed watched folder.".to_string();
            }
            Err(err) => {
                self.status_message = format!("Failed to remove folder: {err}");
            }
        }
    }

    fn poll_background_scans(&mut self) {
        let mut should_reload_movies = false;
        let mut should_reload_dirs = false;

        while let Ok(progress) = self.scan_rx.try_recv() {
            match progress {
                ScanProgress::Indexed(summary) => {
                    should_reload_dirs = true;
                    should_reload_movies = true;
                    self.status_message = format!(
                        "Indexed {} movie(s) across {} folder(s). Generating thumbnails...",
                        summary.total_found, summary.scanned_dirs
                    );
                }
                ScanProgress::ThumbnailsUpdated { generated, total } => {
                    should_reload_movies = true;
                    self.status_message =
                        format!("Generating thumbnails ({generated}/{total})...");
                }
                ScanProgress::SingleThumbnailReady { title } => {
                    should_reload_movies = true;
                    self.status_message = format!("Added \"{title}\" with thumbnail.");
                }
                ScanProgress::TmdbProgress { synced, total } => {
                    should_reload_movies = true;
                    self.status_message = format!("Matching TMDB metadata ({synced}/{total})...");
                }
                ScanProgress::TmdbCompleted { matched, total } => {
                    self.is_syncing_tmdb = false;
                    should_reload_movies = true;
                    self.status_message = if total == 0 {
                        "No movies with a TMDB ID to sync.".to_string()
                    } else {
                        format!("TMDB sync complete: {matched}/{total} movie(s) synced.")
                    };
                }
                ScanProgress::FileValidationProgress {
                    checked,
                    total,
                    missing,
                } => {
                    self.status_message = if missing > 0 {
                        format!("Checking files ({checked}/{total}, {missing} missing)...")
                    } else {
                        format!("Checking files ({checked}/{total})...")
                    };
                }
                ScanProgress::FileValidationCompleted { total, missing } => {
                    self.is_validating_files = false;
                    should_reload_movies = true;
                    self.status_message = if missing == 0 {
                        format!("File check complete: all {total} file(s) found.")
                    } else {
                        format!("File check complete: {missing} of {total} file(s) missing.")
                    };
                }
                ScanProgress::Completed(summary) => {
                    self.is_scanning = false;
                    should_reload_dirs = true;
                    should_reload_movies = true;
                    self.status_message = format!(
                        "Scanned {} folder(s): {} movie(s), {} added, {} marked missing",
                        summary.scanned_dirs,
                        summary.total_found,
                        summary.newly_added,
                        summary.removed_missing,
                    );
                }
                ScanProgress::Error(err) => {
                    self.is_scanning = false;
                    self.is_syncing_tmdb = false;
                    self.is_validating_files = false;
                    self.status_message = format!("Error: {err}");
                }
            }
        }

        while let Ok(search_res) = self.tmdb_search_rx.try_recv() {
            let apply_to = |state: &mut tmdb_search::TmdbSearchState| {
                state.searching = false;
                match &search_res {
                    Ok(results) => {
                        state.error = if results.is_empty() {
                            Some("No TMDB results found.".to_string())
                        } else {
                            None
                        };
                        state.results = results.clone();
                    }
                    Err(err) => {
                        state.error = Some(format!("TMDB search failed: {err}"));
                    }
                }
            };

            if let Some(draft) = self.add_movie_draft.as_mut() {
                apply_to(&mut draft.tmdb_search);
            }
            if let Some(draft) = self.detail_draft.as_mut() {
                apply_to(&mut draft.tmdb_search);
            }
        }

        if should_reload_dirs {
            self.reload_directories();
        }
        if should_reload_movies {
            self.reload_movies();
        }
    }
}

impl eframe::App for MovieDbApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_background_scans();
        self.render_top_bar(ctx);
        self.render_status_bar(ctx);
        self.render_main_content(ctx);
        self.render_folders_modal(ctx);
        self.render_config_window(ctx);
        self.render_add_movie_modal(ctx);
        self.render_detail_modal(ctx);
    }
}

pub(super) fn primary_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    ui.add(
        egui::Button::new(egui::RichText::new(label).color(egui::Color32::WHITE))
            .fill(egui::Color32::from_rgb(79, 70, 229)),
    )
}

fn apply_dark_theme(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.window_fill = egui::Color32::from_rgb(20, 24, 34);
    visuals.panel_fill = egui::Color32::from_rgb(13, 16, 23);
    visuals.selection.bg_fill = egui::Color32::from_rgb(79, 70, 229);
    visuals.widgets.inactive.bg_fill = egui::Color32::from_rgb(30, 36, 51);
    visuals.widgets.hovered.bg_fill = egui::Color32::from_rgb(43, 52, 74);
    ctx.set_visuals(visuals);
}
