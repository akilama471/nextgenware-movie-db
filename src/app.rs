use std::path::PathBuf;
use std::sync::{Arc, mpsc};

use eframe::egui;

use crate::db::Database;
use crate::models::{Movie, MovieQuery, SortDirection, SortField, WatchedDirectory};
use crate::scanner::{
    LibraryWatcher, ScanProgress, scan_all_directories_progressive, spawn_watcher_loop,
};
use crate::util::{
    format_added_date, format_file_size, open_movie_file, path_to_file_uri, reveal_in_explorer,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ExtensionFilter {
    All,
    Mp4,
    Avi,
    Mkv,
}

impl ExtensionFilter {
    const ALL: [Self; 4] = [Self::All, Self::Mp4, Self::Avi, Self::Mkv];

    const fn label(self) -> &'static str {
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

struct DetailDraft {
    movie: Movie,
    title: String,
    year_text: String,
    notes: String,
}

/// Main eframe application state for NextGenWare Movie DB.
pub struct MovieDbApp {
    db: Arc<Database>,
    thumbnails_dir: PathBuf,
    db_path: PathBuf,
    watcher: LibraryWatcher,

    scan_rx: mpsc::Receiver<ScanProgress>,
    scan_tx: mpsc::Sender<ScanProgress>,

    movies: Vec<Movie>,
    directories: Vec<WatchedDirectory>,

    search: String,
    sort_by: SortField,
    sort_dir: SortDirection,
    extension_filter: ExtensionFilter,
    watched_only: bool,

    is_scanning: bool,
    status_message: String,
    show_folders_modal: bool,
    detail_draft: Option<DetailDraft>,
}

impl MovieDbApp {
    /// Initializes the database, filesystem watcher, and startup scan.
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        egui_extras::install_image_loaders(&cc.egui_ctx);
        apply_dark_theme(&cc.egui_ctx);

        let app_data_dir = dirs::data_local_dir()
            .or_else(dirs::data_dir)
            .unwrap_or_else(|| PathBuf::from("."))
            .join("nextgenware-movie-db");
        let db_path = app_data_dir.join("movies.db");
        let thumbnails_dir = app_data_dir.join("thumbnails");

        let db = Arc::new(Database::open(&db_path).expect("failed to open SQLite database"));

        let (watch_tx, watch_rx) = mpsc::sync_channel(16);
        let (scan_tx, scan_rx) = mpsc::channel();

        let watcher = LibraryWatcher::new(watch_tx).expect("failed to initialize file watcher");
        let initial_dirs: Vec<String> = db
            .list_directories()
            .unwrap_or_default()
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
            db_path,
            watcher,
            scan_rx,
            scan_tx,
            movies: Vec::new(),
            directories: Vec::new(),
            search: String::new(),
            sort_by: SortField::Name,
            sort_dir: SortDirection::Asc,
            extension_filter: ExtensionFilter::All,
            watched_only: false,
            is_scanning: false,
            status_message: "Ready".to_string(),
            show_folders_modal: false,
            detail_draft: None,
        };

        app.reload_directories();
        app.reload_movies();
        app.trigger_background_scan(cc.egui_ctx.clone(), "Running startup scan...");
        app
    }

    fn reload_movies(&mut self) {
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
        };
        match self.db.query_movies(&query) {
            Ok(movies) => self.movies = movies,
            Err(err) => self.status_message = format!("Error loading movies: {err}"),
        }
    }

    fn reload_directories(&mut self) {
        match self.db.list_directories() {
            Ok(dirs) => {
                let paths: Vec<String> = dirs.iter().map(|d| d.path.clone()).collect();
                self.watcher.sync_watches(&paths);
                self.directories = dirs;
            }
            Err(err) => self.status_message = format!("Error loading folders: {err}"),
        }
    }

    fn trigger_background_scan(&mut self, ctx: egui::Context, message: &str) {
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

    fn add_folder_via_dialog(&mut self, ctx: &egui::Context) {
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

    fn remove_folder(&mut self, id: i64) {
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
                ScanProgress::Completed(summary) => {
                    self.is_scanning = false;
                    should_reload_dirs = true;
                    should_reload_movies = true;
                    self.status_message = format!(
                        "Scanned {} folder(s): {} movie(s), {} added, {} removed",
                        summary.scanned_dirs,
                        summary.total_found,
                        summary.newly_added,
                        summary.removed_missing,
                    );
                }
                ScanProgress::Error(err) => {
                    self.is_scanning = false;
                    self.status_message = format!("Scan failed: {err}");
                }
            }
        }

        if should_reload_dirs {
            self.reload_directories();
        }
        if should_reload_movies {
            self.reload_movies();
        }
    }

    fn render_top_bar(&mut self, ctx: &egui::Context) {
        let mut filter_changed = false;

        egui::TopBottomPanel::top("top_action_bar")
            .frame(
                egui::Frame::NONE
                    .fill(egui::Color32::from_rgb(20, 24, 34))
                    .inner_margin(egui::Margin::symmetric(14, 10))
                    .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(38, 45, 61))),
            )
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(8.0, 6.0);

                    // Brand chip
                    egui::Frame::NONE
                        .fill(egui::Color32::from_rgba_unmultiplied(99, 102, 241, 35))
                        .stroke(egui::Stroke::new(
                            1.0_f32,
                            egui::Color32::from_rgba_unmultiplied(99, 102, 241, 90),
                        ))
                        .corner_radius(8.0)
                        .inner_margin(egui::Margin::symmetric(10, 5))
                        .show(ui, |ui| {
                            ui.label(
                                egui::RichText::new("MovieDB")
                                    .strong()
                                    .color(egui::Color32::from_rgb(165, 180, 252)),
                            );
                        });

                    if primary_button(ui, "+ Add Folder")
                        .on_hover_text("Add a movie folder to scan automatically")
                        .clicked()
                    {
                        self.add_folder_via_dialog(ctx);
                    }

                    if ui
                        .button(format!("Folders ({})", self.directories.len()))
                        .on_hover_text("Manage watched folders & database location")
                        .clicked()
                    {
                        self.show_folders_modal = true;
                    }

                    let rescan_label = if self.is_scanning {
                        "Scanning..."
                    } else {
                        "Rescan"
                    };
                    if ui
                        .add_enabled(!self.is_scanning, egui::Button::new(rescan_label))
                        .on_hover_text("Rescan all watched folders for *.mp4, *.avi, *.mkv")
                        .clicked()
                    {
                        self.trigger_background_scan(ctx.clone(), "Scanning watched folders...");
                    }

                    ui.separator();

                    let is_name_sort = self.sort_by == SortField::Name;
                    let name_label = if is_name_sort {
                        if self.sort_dir == SortDirection::Asc {
                            "Name ↑"
                        } else {
                            "Name ↓"
                        }
                    } else {
                        "Name"
                    };
                    if ui
                        .selectable_label(is_name_sort, name_label)
                        .on_hover_text("Sort by Name")
                        .clicked()
                    {
                        if is_name_sort {
                            self.sort_dir = toggle_dir(self.sort_dir);
                        } else {
                            self.sort_by = SortField::Name;
                            self.sort_dir = SortDirection::Asc;
                        }
                        filter_changed = true;
                    }

                    let is_date_sort = self.sort_by == SortField::AddedDate;
                    let date_label = if is_date_sort {
                        if self.sort_dir == SortDirection::Asc {
                            "Date ↑"
                        } else {
                            "Date ↓"
                        }
                    } else {
                        "Date"
                    };
                    if ui
                        .selectable_label(is_date_sort, date_label)
                        .on_hover_text("Sort by Added Date")
                        .clicked()
                    {
                        if is_date_sort {
                            self.sort_dir = toggle_dir(self.sort_dir);
                        } else {
                            self.sort_by = SortField::AddedDate;
                            self.sort_dir = SortDirection::Desc;
                        }
                        filter_changed = true;
                    }

                    ui.separator();

                    for ext in ExtensionFilter::ALL {
                        if ui
                            .selectable_label(self.extension_filter == ext, ext.label())
                            .clicked()
                        {
                            self.extension_filter = ext;
                            filter_changed = true;
                        }
                    }

                    if ui
                        .selectable_label(self.watched_only, "Watched")
                        .on_hover_text("Show watched movies only")
                        .clicked()
                    {
                        self.watched_only = !self.watched_only;
                        filter_changed = true;
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if !self.search.is_empty() && ui.small_button("✕").clicked() {
                            self.search.clear();
                            filter_changed = true;
                        }
                        let search_resp = ui.add(
                            egui::TextEdit::singleline(&mut self.search)
                                .desired_width(190.0)
                                .hint_text("Search movies..."),
                        );
                        if search_resp.changed() {
                            filter_changed = true;
                        }
                    });
                });
            });

        if filter_changed {
            self.reload_movies();
        }
    }

    fn render_status_bar(&self, ctx: &egui::Context) {
        let total_size: i64 = self.movies.iter().map(|m| m.file_size).sum();
        let movie_word = if self.movies.len() == 1 {
            "movie"
        } else {
            "movies"
        };
        let folder_word = if self.directories.len() == 1 {
            "folder"
        } else {
            "folders"
        };

        egui::TopBottomPanel::bottom("status_bar")
            .frame(
                egui::Frame::NONE
                    .fill(egui::Color32::from_rgb(17, 20, 29))
                    .inner_margin(egui::Margin::symmetric(14, 6))
                    .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(38, 45, 61))),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(&self.status_message)
                            .small()
                            .color(egui::Color32::from_rgb(156, 163, 175)),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(format!(
                                "{} {} • {} • {} watched {}",
                                self.movies.len(),
                                movie_word,
                                format_file_size(total_size),
                                self.directories.len(),
                                folder_word
                            ))
                            .small()
                            .color(egui::Color32::from_rgb(156, 163, 175)),
                        );
                    });
                });
            });
    }

    fn render_main_content(&mut self, ctx: &egui::Context) {
        let mut play_path: Option<String> = None;
        let mut reveal_path: Option<String> = None;
        let mut toggle_watched: Option<(i64, bool)> = None;
        let mut inspect_movie: Option<Movie> = None;
        let mut trigger_add_folder = false;

        egui::CentralPanel::default()
            .frame(
                egui::Frame::NONE
                    .fill(egui::Color32::from_rgb(13, 16, 23))
                    .inner_margin(egui::Margin::same(16)),
            )
            .show(ctx, |ui| {
                if self.movies.is_empty() {
                    ui.centered_and_justified(|ui| {
                        ui.vertical_centered(|ui| {
                            ui.add_space(ui.available_height() * 0.25);
                            if self.directories.is_empty() {
                                ui.heading("Your Movie Library is Empty");
                                ui.add_space(8.0);
                                ui.label(
                                    egui::RichText::new(
                                        "Add one or more local folders to automatically scan and index your .mp4, .avi, and .mkv movies with thumbnail previews.",
                                    )
                                    .color(egui::Color32::from_rgb(156, 163, 175)),
                                );
                                ui.add_space(14.0);
                                if primary_button(ui, "+ Add Movie Folder").clicked() {
                                    trigger_add_folder = true;
                                }
                            } else {
                                ui.heading("No Matching Movies Found");
                                ui.add_space(8.0);
                                ui.label(
                                    egui::RichText::new(
                                        "Try clearing your search query or changing the format/watched filters.",
                                    )
                                    .color(egui::Color32::from_rgb(156, 163, 175)),
                                );
                            }
                        });
                    });
                    return;
                }

                let spacing = 14.0_f32;
                let min_card_width = 230.0_f32;
                let avail_width = ui.available_width().max(min_card_width);
                let cols = ((avail_width + spacing) / (min_card_width + spacing))
                    .floor()
                    .max(1.0) as usize;
                let card_width =
                    (avail_width - spacing * (cols as f32 - 1.0)) / (cols as f32);

                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for row in self.movies.chunks(cols) {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = spacing;
                                for movie in row {
                                    render_movie_card(
                                        ui,
                                        movie,
                                        card_width,
                                        &mut play_path,
                                        &mut reveal_path,
                                        &mut toggle_watched,
                                        &mut inspect_movie,
                                    );
                                }
                            });
                            ui.add_space(spacing);
                        }
                    });
            });

        if trigger_add_folder {
            self.add_folder_via_dialog(ctx);
        }
        if let Some(path) = play_path
            && let Err(err) = open_movie_file(&path)
        {
            self.status_message = err;
        }
        if let Some(path) = reveal_path
            && let Err(err) = reveal_in_explorer(&path)
        {
            self.status_message = err;
        }
        if let Some((movie_id, watched)) = toggle_watched {
            match self.db.set_watched(movie_id, watched) {
                Ok(()) => self.reload_movies(),
                Err(err) => self.status_message = format!("Failed to update watched status: {err}"),
            }
        }
        if let Some(movie) = inspect_movie {
            self.detail_draft = Some(DetailDraft {
                title: movie.title.clone(),
                year_text: movie.year.map(|y| y.to_string()).unwrap_or_default(),
                notes: movie.notes.clone(),
                movie,
            });
        }
    }

    fn render_folders_modal(&mut self, ctx: &egui::Context) {
        if !self.show_folders_modal {
            return;
        }

        let mut open = true;
        let mut remove_id: Option<i64> = None;
        let mut trigger_add = false;

        egui::Window::new("Watched Movie Folders")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .default_width(520.0)
            .show(ctx, |ui| {
                egui::Frame::NONE
                    .fill(egui::Color32::from_rgba_unmultiplied(99, 102, 241, 24))
                    .stroke(egui::Stroke::new(
                        1.0_f32,
                        egui::Color32::from_rgba_unmultiplied(99, 102, 241, 60),
                    ))
                    .corner_radius(8.0)
                    .inner_margin(egui::Margin::same(10))
                    .show(ui, |ui| {
                        ui.label(egui::RichText::new("SQLite Database Location").strong());
                        ui.label(
                            egui::RichText::new(self.db_path.to_string_lossy().as_ref())
                                .small()
                                .color(egui::Color32::from_rgb(156, 163, 175)),
                        );
                    });

                ui.add_space(10.0);

                if self.directories.is_empty() {
                    ui.label(
                        egui::RichText::new(
                            "No folders configured yet. Add a folder to automatically scan for .mp4, .avi, and .mkv files.",
                        )
                        .color(egui::Color32::from_rgb(156, 163, 175)),
                    );
                } else {
                    egui::ScrollArea::vertical()
                        .max_height(260.0)
                        .show(ui, |ui| {
                            for dir in &self.directories {
                                egui::Frame::NONE
                                    .fill(egui::Color32::from_rgb(24, 29, 41))
                                    .stroke(egui::Stroke::new(
                                        1.0_f32,
                                        egui::Color32::from_rgb(44, 52, 70),
                                    ))
                                    .corner_radius(8.0)
                                    .inner_margin(egui::Margin::same(10))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.vertical(|ui| {
                                                ui.label(egui::RichText::new(&dir.path).strong());
                                                let word = if dir.movie_count == 1 {
                                                    "movie"
                                                } else {
                                                    "movies"
                                                };
                                                ui.label(
                                                    egui::RichText::new(format!(
                                                        "{} {word} indexed",
                                                        dir.movie_count
                                                    ))
                                                    .small()
                                                    .color(egui::Color32::from_rgb(156, 163, 175)),
                                                );
                                            });
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    if ui
                                                        .button(
                                                            egui::RichText::new("Remove").color(
                                                                egui::Color32::from_rgb(
                                                                    248, 113, 113,
                                                                ),
                                                            ),
                                                        )
                                                        .clicked()
                                                    {
                                                        remove_id = Some(dir.id);
                                                    }
                                                },
                                            );
                                        });
                                    });
                                ui.add_space(6.0);
                            }
                        });
                }

                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if primary_button(ui, "+ Add Folder").clicked() {
                        trigger_add = true;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Close").clicked() {
                            self.show_folders_modal = false;
                        }
                    });
                });
            });

        if !open {
            self.show_folders_modal = false;
        }
        if let Some(id) = remove_id {
            self.remove_folder(id);
        }
        if trigger_add {
            self.add_folder_via_dialog(ctx);
        }
    }

    fn render_detail_modal(&mut self, ctx: &egui::Context) {
        let Some(mut draft) = self.detail_draft.take() else {
            return;
        };

        let mut open = true;
        let mut save_clicked = false;
        let mut close_clicked = false;
        let mut play_path: Option<String> = None;
        let mut reveal_path: Option<String> = None;

        egui::Window::new("Movie Details")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .default_width(480.0)
            .show(ctx, |ui| {
                ui.label("Title");
                ui.add(egui::TextEdit::singleline(&mut draft.title).desired_width(f32::INFINITY));
                ui.add_space(8.0);

                ui.label("Release Year");
                ui.add(
                    egui::TextEdit::singleline(&mut draft.year_text)
                        .hint_text("e.g. 2010")
                        .desired_width(140.0),
                );
                ui.add_space(8.0);

                ui.label("Notes");
                ui.add(
                    egui::TextEdit::multiline(&mut draft.notes)
                        .desired_rows(3)
                        .hint_text("Personal notes, genre, rating...")
                        .desired_width(f32::INFINITY),
                );
                ui.add_space(10.0);

                egui::Frame::NONE
                    .fill(egui::Color32::from_rgb(15, 19, 28))
                    .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(38, 45, 61)))
                    .corner_radius(8.0)
                    .inner_margin(egui::Margin::same(10))
                    .show(ui, |ui| {
                        ui.label(
                            egui::RichText::new(format!("File: {}", draft.movie.file_name)).small(),
                        );
                        ui.label(
                            egui::RichText::new(format!("Path: {}", draft.movie.file_path)).small(),
                        );
                        ui.label(
                            egui::RichText::new(format!(
                                "Size: {} • Format: {} • Added: {}",
                                format_file_size(draft.movie.file_size),
                                draft.movie.extension.to_uppercase(),
                                format_added_date(draft.movie.added_at),
                            ))
                            .small()
                            .color(egui::Color32::from_rgb(156, 163, 175)),
                        );
                    });

                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if ui.button("▶ Play").clicked() {
                        play_path = Some(draft.movie.file_path.clone());
                    }
                    if ui.button("Open Folder").clicked() {
                        reveal_path = Some(draft.movie.file_path.clone());
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let can_save = !draft.title.trim().is_empty();
                        if ui
                            .add_enabled(
                                can_save,
                                egui::Button::new(
                                    egui::RichText::new("Save").color(egui::Color32::WHITE),
                                )
                                .fill(egui::Color32::from_rgb(79, 70, 229)),
                            )
                            .clicked()
                        {
                            save_clicked = true;
                        }
                        if ui.button("Cancel").clicked() {
                            close_clicked = true;
                        }
                    });
                });
            });

        if let Some(path) = play_path
            && let Err(err) = open_movie_file(&path)
        {
            self.status_message = err;
        }
        if let Some(path) = reveal_path
            && let Err(err) = reveal_in_explorer(&path)
        {
            self.status_message = err;
        }

        if save_clicked {
            let trimmed_title = draft.title.trim().to_string();
            let parsed_year = draft.year_text.trim().parse::<i32>().ok();
            match self.db.update_movie_details(
                draft.movie.id,
                &trimmed_title,
                parsed_year,
                &draft.notes,
            ) {
                Ok(()) => {
                    self.reload_movies();
                    self.status_message = format!("Updated \"{trimmed_title}\".");
                }
                Err(err) => {
                    self.status_message = format!("Failed to save movie details: {err}");
                    self.detail_draft = Some(draft);
                }
            }
        } else if open && !close_clicked {
            self.detail_draft = Some(draft);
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
        self.render_detail_modal(ctx);
    }
}

fn render_movie_card(
    ui: &mut egui::Ui,
    movie: &Movie,
    card_width: f32,
    play_path: &mut Option<String>,
    reveal_path: &mut Option<String>,
    toggle_watched: &mut Option<(i64, bool)>,
    inspect_movie: &mut Option<Movie>,
) {
    let thumb_height = (card_width * 9.0 / 16.0).round();

    egui::Frame::NONE
        .fill(egui::Color32::from_rgb(22, 27, 38))
        .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(40, 48, 66)))
        .corner_radius(10.0)
        .inner_margin(egui::Margin::same(0))
        .show(ui, |ui| {
            ui.set_width(card_width);
            ui.vertical(|ui| {
                // Thumbnail area
                let (thumb_rect, thumb_resp) = ui.allocate_exact_size(
                    egui::vec2(card_width, thumb_height),
                    egui::Sense::click(),
                );
                if thumb_resp.double_clicked() {
                    *play_path = Some(movie.file_path.clone());
                }
                thumb_resp.on_hover_text(&movie.file_path);

                let painter = ui.painter_at(thumb_rect);
                painter.rect_filled(thumb_rect, 0.0, egui::Color32::from_rgb(15, 18, 26));

                if let Some(thumb) = &movie.thumbnail_path {
                    let uri = path_to_file_uri(thumb);
                    egui::Image::from_uri(uri)
                        .maintain_aspect_ratio(true)
                        .fit_to_exact_size(thumb_rect.size())
                        .paint_at(ui, thumb_rect);
                } else {
                    painter.text(
                        thumb_rect.center(),
                        egui::Align2::CENTER_CENTER,
                        &movie.title,
                        egui::FontId::proportional(13.0),
                        egui::Color32::from_rgb(148, 163, 184),
                    );
                }

                // Extension badge (top-left)
                let ext_text = movie.extension.to_uppercase();
                let ext_pos = thumb_rect.left_top() + egui::vec2(8.0, 8.0);
                let ext_galley = painter.layout_no_wrap(
                    ext_text,
                    egui::FontId::proportional(10.5),
                    egui::Color32::WHITE,
                );
                let ext_bg = egui::Rect::from_min_size(
                    ext_pos,
                    ext_galley.size() + egui::vec2(10.0, 4.0),
                );
                painter.rect_filled(
                    ext_bg,
                    4.0,
                    egui::Color32::from_rgba_unmultiplied(15, 23, 42, 210),
                );
                painter.galley(ext_pos + egui::vec2(5.0, 2.0), ext_galley, egui::Color32::WHITE);

                // Watched badge (top-right)
                if movie.watched {
                    let watched_galley = painter.layout_no_wrap(
                        "✓ Watched".to_string(),
                        egui::FontId::proportional(10.5),
                        egui::Color32::from_rgb(167, 243, 208),
                    );
                    let w_size = watched_galley.size() + egui::vec2(10.0, 4.0);
                    let w_pos = egui::pos2(thumb_rect.right() - w_size.x - 8.0, thumb_rect.top() + 8.0);
                    painter.rect_filled(
                        egui::Rect::from_min_size(w_pos, w_size),
                        4.0,
                        egui::Color32::from_rgba_unmultiplied(6, 78, 59, 220),
                    );
                    painter.galley(
                        w_pos + egui::vec2(5.0, 2.0),
                        watched_galley,
                        egui::Color32::from_rgb(167, 243, 208),
                    );
                }

                // Card body
                egui::Frame::NONE
                    .inner_margin(egui::Margin::same(10))
                    .show(ui, |ui| {
                        let title_text = match movie.year {
                            Some(y) => format!("{} ({y})", movie.title),
                            None => movie.title.clone(),
                        };
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(title_text)
                                    .strong()
                                    .size(13.5)
                                    .color(egui::Color32::from_rgb(241, 245, 249)),
                            )
                            .truncate(),
                        );

                        ui.add_space(2.0);
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(format_file_size(movie.file_size))
                                    .small()
                                    .color(egui::Color32::from_rgb(148, 163, 184)),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.label(
                                        egui::RichText::new(format_added_date(movie.added_at))
                                            .small()
                                            .color(egui::Color32::from_rgb(148, 163, 184)),
                                    );
                                },
                            );
                        });

                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            if ui
                                .small_button("▶ Play")
                                .on_hover_text("Play in default media player")
                                .clicked()
                            {
                                *play_path = Some(movie.file_path.clone());
                            }
                            let watch_label = if movie.watched { "Unwatch" } else { "Watched" };
                            if ui
                                .small_button(watch_label)
                                .on_hover_text(if movie.watched {
                                    "Mark as unwatched"
                                } else {
                                    "Mark as watched"
                                })
                                .clicked()
                            {
                                *toggle_watched = Some((movie.id, !movie.watched));
                            }
                            if ui
                                .small_button("Folder")
                                .on_hover_text("Show in Explorer")
                                .clicked()
                            {
                                *reveal_path = Some(movie.file_path.clone());
                            }
                            if ui
                                .small_button("Info")
                                .on_hover_text("Movie details & edit")
                                .clicked()
                            {
                                *inspect_movie = Some(movie.clone());
                            }
                        });
                    });
            });
        });
}

fn primary_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    ui.add(
        egui::Button::new(egui::RichText::new(label).color(egui::Color32::WHITE))
            .fill(egui::Color32::from_rgb(79, 70, 229)),
    )
}

fn toggle_dir(dir: SortDirection) -> SortDirection {
    match dir {
        SortDirection::Asc => SortDirection::Desc,
        SortDirection::Desc => SortDirection::Asc,
    }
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
