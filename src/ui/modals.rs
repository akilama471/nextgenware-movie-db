use std::path::PathBuf;

use eframe::egui;

use crate::db::IndividualMovieInput;
use crate::duplicates::{DuplicateReason, find_potential_duplicates};
use crate::models::Movie;
use crate::scanner::{ExtractedMovieMetadata, spawn_single_thumbnail_job};
use crate::tmdb::{spawn_apply_tmdb_match, spawn_fetch_by_tmdb_id, spawn_tmdb_search};
use crate::util::{
    format_added_date, format_file_size, open_movie_file, reveal_in_explorer,
};
use super::tmdb_search::{TmdbSearchAction, TmdbSearchState, render_tmdb_search_panel};
use super::{MovieDbApp, primary_button};

pub(super) struct AddMovieDraft {
    pub meta: ExtractedMovieMetadata,
    pub title: String,
    pub year_text: String,
    pub country: String,
    pub tmdb_id_input: String,
    pub overview: String,
    pub tmdb_search: TmdbSearchState,
}

impl AddMovieDraft {
    pub(super) fn from_extracted(meta: ExtractedMovieMetadata) -> Self {
        let search_query = meta.title.clone();
        Self {
            title: meta.title.clone(),
            year_text: meta.year.map(|y| y.to_string()).unwrap_or_default(),
            country: meta.country.clone(),
            tmdb_id_input: String::new(),
            overview: String::new(),
            tmdb_search: TmdbSearchState::with_query(search_query),
            meta,
        }
    }
}

pub(super) struct DetailDraft {
    pub movie: Movie,
    pub title: String,
    pub year_text: String,
    pub country: String,
    pub notes: String,
    pub tmdb_id_input: String,
    pub tmdb_search: TmdbSearchState,
}

impl DetailDraft {
    pub(super) fn from_movie(movie: Movie) -> Self {
        let mut tmdb_search = TmdbSearchState::with_query(movie.title.clone());
        tmdb_search.selected_tmdb_id = movie.tmdb_id.clone();
        Self {
            title: movie.title.clone(),
            year_text: movie.year.map(|y| y.to_string()).unwrap_or_default(),
            country: movie.country.clone(),
            notes: movie.notes.clone(),
            tmdb_id_input: movie.tmdb_id.clone().unwrap_or_default(),
            tmdb_search,
            movie,
        }
    }
}

impl MovieDbApp {
    pub(super) fn render_folders_modal(&mut self, ctx: &egui::Context) {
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

    pub(super) fn render_add_movie_modal(&mut self, ctx: &egui::Context) {
        let Some(mut draft) = self.add_movie_draft.take() else {
            return;
        };

        let mut open = true;
        let mut save_clicked = false;
        let mut cancel_clicked = false;
        let mut change_file_clicked = false;
        let mut search_action = TmdbSearchAction::None;

        let tmdb_candidate = (!draft.tmdb_id_input.trim().is_empty())
            .then_some(draft.tmdb_id_input.trim());
        let potential_duplicates = find_potential_duplicates(
            &self.all_movies,
            &draft.meta.file_path,
            &draft.title,
            tmdb_candidate,
        );
        let has_exact_path = potential_duplicates
            .iter()
            .any(|m| m.reason == DuplicateReason::FilePath);

        egui::Window::new("Add Movie")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .default_width(820.0)
            .show(ctx, |ui| {
                ui.columns(2, |cols| {
                    // Left column: Movie fields
                    cols[0].horizontal(|ui| {
                        ui.label(egui::RichText::new("Selected File").strong());
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("Change File...").clicked() {
                                change_file_clicked = true;
                            }
                        });
                    });
                    cols[0].label(
                        egui::RichText::new(&draft.meta.file_path)
                            .small()
                            .color(egui::Color32::from_rgb(156, 163, 175)),
                    );
                    cols[0].add_space(10.0);

                    cols[0].label("Movie Name");
                    cols[0].add(
                        egui::TextEdit::singleline(&mut draft.title).desired_width(f32::INFINITY),
                    );
                    cols[0].add_space(8.0);

                    cols[0].horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label("Year");
                            ui.add(
                                egui::TextEdit::singleline(&mut draft.year_text)
                                    .hint_text("e.g. 2010")
                                    .desired_width(110.0),
                            );
                        });
                        ui.add_space(12.0);
                        ui.vertical(|ui| {
                            ui.label("Country");
                            ui.add(
                                egui::TextEdit::singleline(&mut draft.country)
                                    .hint_text("e.g. USA")
                                    .desired_width(f32::INFINITY),
                            );
                        });
                    });
                    cols[0].add_space(8.0);

                    cols[0].label("TMDB ID (auto-filled on double-click)");
                    cols[0].add(
                        egui::TextEdit::singleline(&mut draft.tmdb_id_input)
                            .hint_text("movie/1560275")
                            .desired_width(f32::INFINITY),
                    );
                    cols[0].add_space(10.0);

                    egui::Frame::NONE
                        .fill(egui::Color32::from_rgb(15, 19, 28))
                        .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(38, 45, 61)))
                        .corner_radius(8.0)
                        .inner_margin(egui::Margin::same(10))
                        .show(&mut cols[0], |ui| {
                            ui.label(
                                egui::RichText::new(format!(
                                    "File: {} • Size: {} • Format: {}",
                                    draft.meta.file_name,
                                    format_file_size(draft.meta.file_size),
                                    draft.meta.extension.to_uppercase(),
                                ))
                                .small()
                                .color(egui::Color32::from_rgb(156, 163, 175)),
                            );
                        });

                    if !potential_duplicates.is_empty() {
                        cols[0].add_space(8.0);
                        egui::Frame::NONE
                            .fill(egui::Color32::from_rgba_unmultiplied(245, 158, 11, 28))
                            .stroke(egui::Stroke::new(
                                1.0_f32,
                                egui::Color32::from_rgba_unmultiplied(245, 158, 11, 120),
                            ))
                            .corner_radius(8.0)
                            .inner_margin(egui::Margin::same(10))
                            .show(&mut cols[0], |ui| {
                                ui.label(
                                    egui::RichText::new(format!(
                                        "⚠ Potential Duplicate Detected ({} match{})",
                                        potential_duplicates.len(),
                                        if potential_duplicates.len() == 1 { "" } else { "es" }
                                    ))
                                    .strong()
                                    .color(egui::Color32::from_rgb(252, 211, 77)),
                                );
                                ui.add_space(4.0);
                                for dup in potential_duplicates.iter().take(3) {
                                    let year_str = dup
                                        .movie
                                        .year
                                        .map(|y| format!(" ({y})"))
                                        .unwrap_or_default();
                                    ui.label(
                                        egui::RichText::new(format!(
                                            "• {}{} [{} • {} • {}]",
                                            dup.movie.title,
                                            year_str,
                                            dup.reason.label(),
                                            dup.movie.extension.to_uppercase(),
                                            format_file_size(dup.movie.file_size),
                                        ))
                                        .small()
                                        .color(egui::Color32::from_rgb(254, 243, 199)),
                                    );
                                    ui.label(
                                        egui::RichText::new(&dup.movie.file_path)
                                            .small()
                                            .color(egui::Color32::from_rgb(203, 213, 225)),
                                    );
                                }
                                if potential_duplicates.len() > 3 {
                                    ui.label(
                                        egui::RichText::new(format!(
                                            "...and {} more",
                                            potential_duplicates.len() - 3
                                        ))
                                        .small()
                                        .color(egui::Color32::from_rgb(252, 211, 77)),
                                    );
                                }
                            });
                    }

                    // Right column: TMDB search results UI
                    search_action =
                        render_tmdb_search_panel(&mut cols[1], &mut draft.tmdb_search, 270.0);
                });

                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let can_save = !draft.title.trim().is_empty();
                        let save_label = if has_exact_path {
                            "Update Existing"
                        } else if !potential_duplicates.is_empty() {
                            "Add Anyway"
                        } else {
                            "Add Movie"
                        };
                        if ui
                            .add_enabled(
                                can_save,
                                egui::Button::new(
                                    egui::RichText::new(save_label).color(egui::Color32::WHITE),
                                )
                                .fill(egui::Color32::from_rgb(79, 70, 229)),
                            )
                            .clicked()
                        {
                            save_clicked = true;
                        }
                        if ui.button("Cancel").clicked() {
                            cancel_clicked = true;
                        }
                    });
                });
            });

        if change_file_clicked {
            self.add_movie_draft = Some(draft);
            self.pick_movie_file_for_add(ctx);
            return;
        }

        match search_action {
            TmdbSearchAction::Search(query) => {
                draft.tmdb_search.searching = true;
                draft.tmdb_search.error = None;
                spawn_tmdb_search(query, self.tmdb_search_tx.clone(), ctx.clone());
            }
            TmdbSearchAction::Selected(selected) => {
                draft.title = selected.title.clone();
                if let Some(y) = selected.year {
                    draft.year_text = y.to_string();
                }
                if !selected.description.is_empty() {
                    draft.overview = selected.description.clone();
                }
                if let Some(tid) = selected.tmdb_id {
                    draft.tmdb_id_input = tid.clone();
                    draft.tmdb_search.selected_tmdb_id = Some(tid.clone());
                    self.status_message = format!("Selected TMDB match \"{}\" ({tid}).", selected.title);
                }
            }
            TmdbSearchAction::None => {}
        }

        if save_clicked {
            let trimmed_title = draft.title.trim().to_string();
            let parsed_year = draft.year_text.trim().parse::<i32>().ok();
            let tmdb_id = (!draft.tmdb_id_input.trim().is_empty())
                .then(|| draft.tmdb_id_input.trim().to_string());
            let input = IndividualMovieInput {
                title: trimmed_title.clone(),
                year: parsed_year,
                country: draft.country.trim().to_string(),
                tmdb_id: tmdb_id.clone(),
                overview: draft.overview.clone(),
                file_name: draft.meta.file_name.clone(),
                file_path: draft.meta.file_path.clone(),
                directory_path: draft.meta.directory_path.clone(),
                extension: draft.meta.extension.clone(),
                file_size: draft.meta.file_size,
                added_at: draft.meta.added_at,
            };
            match self.db.add_individual_movie(&input) {
                Ok(movie_id) => {
                    self.reload_movies();
                    self.status_message = format!("Added \"{trimmed_title}\".");
                    spawn_single_thumbnail_job(
                        std::sync::Arc::clone(&self.db),
                        movie_id,
                        trimmed_title,
                        PathBuf::from(&input.file_path),
                        self.thumbnails_dir.clone(),
                        self.scan_tx.clone(),
                        ctx.clone(),
                    );
                    if let Some(tid) = tmdb_id {
                        spawn_fetch_by_tmdb_id(
                            std::sync::Arc::clone(&self.db),
                            movie_id,
                            tid,
                            self.posters_dir.clone(),
                            self.scan_tx.clone(),
                            ctx.clone(),
                        );
                    }
                }
                Err(err) => {
                    self.status_message = format!("Failed to add movie: {err}");
                    self.add_movie_draft = Some(draft);
                }
            }
        } else if open && !cancel_clicked {
            self.add_movie_draft = Some(draft);
        }
    }

    pub(super) fn render_detail_modal(&mut self, ctx: &egui::Context) {
        let Some(mut draft) = self.detail_draft.take() else {
            return;
        };

        let mut open = true;
        let mut save_clicked = false;
        let mut close_clicked = false;
        let mut remove_clicked = false;
        let mut play_path: Option<String> = None;
        let mut reveal_path: Option<String> = None;
        let mut fetch_tmdb_id: Option<String> = None;
        let mut detail_search_action = TmdbSearchAction::None;

        egui::Window::new("Movie Details")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .default_width(520.0)
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .max_height(520.0)
                    .show(ui, |ui| {
                        if draft.movie.is_missing {
                            egui::Frame::NONE
                                .fill(egui::Color32::from_rgba_unmultiplied(239, 68, 68, 28))
                                .stroke(egui::Stroke::new(
                                    1.0_f32,
                                    egui::Color32::from_rgba_unmultiplied(239, 68, 68, 120),
                                ))
                                .corner_radius(8.0)
                                .inner_margin(egui::Margin::same(10))
                                .show(ui, |ui| {
                                    ui.label(
                                        egui::RichText::new("⚠ Movie file is missing from disk")
                                            .strong()
                                            .color(egui::Color32::from_rgb(252, 165, 165)),
                                    );
                                    ui.label(
                                        egui::RichText::new(&draft.movie.file_path)
                                            .small()
                                            .color(egui::Color32::from_rgb(254, 202, 202)),
                                    );
                                });
                            ui.add_space(8.0);
                        }

                        ui.label("Title");
                        ui.add(
                            egui::TextEdit::singleline(&mut draft.title)
                                .desired_width(f32::INFINITY),
                        );
                        ui.add_space(6.0);

                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.label("Release Year");
                                ui.add(
                                    egui::TextEdit::singleline(&mut draft.year_text)
                                        .hint_text("e.g. 2010")
                                        .desired_width(120.0),
                                );
                            });
                            ui.add_space(12.0);
                            ui.vertical(|ui| {
                                ui.label("Country");
                                ui.add(
                                    egui::TextEdit::singleline(&mut draft.country)
                                        .hint_text("e.g. USA")
                                        .desired_width(f32::INFINITY),
                                );
                            });
                        });
                        ui.add_space(6.0);

                        if !draft.movie.overview.is_empty() {
                            ui.label("TMDB Overview");
                            ui.label(
                                egui::RichText::new(&draft.movie.overview)
                                    .small()
                                    .color(egui::Color32::from_rgb(203, 213, 225)),
                            );
                            ui.add_space(6.0);
                        }

                        ui.label("Notes");
                        ui.add(
                            egui::TextEdit::multiline(&mut draft.notes)
                                .desired_rows(2)
                                .hint_text("Personal notes, genre, rating...")
                                .desired_width(f32::INFINITY),
                        );
                        ui.add_space(8.0);

                        // TMDB Search & Match section
                        egui::Frame::NONE
                            .fill(egui::Color32::from_rgb(18, 23, 34))
                            .stroke(egui::Stroke::new(
                                1.0_f32,
                                egui::Color32::from_rgb(44, 52, 70),
                            ))
                            .corner_radius(8.0)
                            .inner_margin(egui::Margin::same(10))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(egui::RichText::new("TMDB Match").strong());
                                    if let Some(tid) = &draft.movie.tmdb_id {
                                        ui.label(
                                            egui::RichText::new(format!("({tid})"))
                                                .small()
                                                .color(egui::Color32::from_rgb(165, 180, 252)),
                                        );
                                    }
                                });
                                ui.add_space(4.0);
                                ui.horizontal(|ui| {
                                    ui.add(
                                        egui::TextEdit::singleline(&mut draft.tmdb_id_input)
                                            .hint_text("movie/1560275")
                                            .desired_width(180.0),
                                    );
                                    if ui
                                        .add_enabled(
                                            !draft.tmdb_id_input.trim().is_empty(),
                                            egui::Button::new("Fetch by ID"),
                                        )
                                        .on_hover_text(
                                            "Scrape details from https://www.themoviedb.org/{tmdb_id}",
                                        )
                                        .clicked()
                                    {
                                        fetch_tmdb_id =
                                            Some(draft.tmdb_id_input.trim().to_string());
                                    }
                                });
                                ui.add_space(6.0);
                                detail_search_action = render_tmdb_search_panel(
                                    ui,
                                    &mut draft.tmdb_search,
                                    180.0,
                                );
                            });

                        ui.add_space(8.0);
                        egui::Frame::NONE
                            .fill(egui::Color32::from_rgb(15, 19, 28))
                            .stroke(egui::Stroke::new(
                                1.0_f32,
                                egui::Color32::from_rgb(38, 45, 61),
                            ))
                            .corner_radius(8.0)
                            .inner_margin(egui::Margin::same(10))
                            .show(ui, |ui| {
                                ui.label(
                                    egui::RichText::new(format!("File: {}", draft.movie.file_name))
                                        .small(),
                                );
                                ui.label(
                                    egui::RichText::new(format!("Path: {}", draft.movie.file_path))
                                        .small(),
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
                    });

                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui.button("▶ Play").clicked() {
                        play_path = Some(draft.movie.file_path.clone());
                    }
                    if ui.button("Open Folder").clicked() {
                        reveal_path = Some(draft.movie.file_path.clone());
                    }
                    if ui
                        .button(
                            egui::RichText::new("Remove from Library")
                                .color(egui::Color32::from_rgb(248, 113, 113)),
                        )
                        .clicked()
                    {
                        remove_clicked = true;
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

        if let Some(tid) = fetch_tmdb_id {
            self.status_message = format!("Fetching TMDB details for {tid}...");
            spawn_fetch_by_tmdb_id(
                std::sync::Arc::clone(&self.db),
                draft.movie.id,
                tid,
                self.posters_dir.clone(),
                self.scan_tx.clone(),
                ctx.clone(),
            );
        }

        match detail_search_action {
            TmdbSearchAction::Search(query) => {
                draft.tmdb_search.searching = true;
                draft.tmdb_search.error = None;
                spawn_tmdb_search(query, self.tmdb_search_tx.clone(), ctx.clone());
            }
            TmdbSearchAction::Selected(selected) => {
                draft.title = selected.title.clone();
                if let Some(y) = selected.year {
                    draft.year_text = y.to_string();
                }
                if let Some(tid) = &selected.tmdb_id {
                    draft.tmdb_id_input = tid.clone();
                    draft.tmdb_search.selected_tmdb_id = Some(tid.clone());
                }
                draft.movie.tmdb_id = selected.tmdb_id.clone();
                draft.movie.overview = selected.description.clone();
                self.status_message = format!("Applying TMDB match \"{}\"...", selected.title);
                spawn_apply_tmdb_match(
                    std::sync::Arc::clone(&self.db),
                    draft.movie.id,
                    selected,
                    self.posters_dir.clone(),
                    self.scan_tx.clone(),
                    ctx.clone(),
                );
            }
            TmdbSearchAction::None => {}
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

        if remove_clicked {
            match self.db.delete_movie(draft.movie.id) {
                Ok(()) => {
                    self.reload_movies();
                    self.status_message = format!("Removed \"{}\" from library.", draft.movie.title);
                }
                Err(err) => {
                    self.status_message = format!("Failed to remove movie: {err}");
                    self.detail_draft = Some(draft);
                }
            }
            return;
        }

        if save_clicked {
            let trimmed_title = draft.title.trim().to_string();
            let parsed_year = draft.year_text.trim().parse::<i32>().ok();
            match self.db.update_movie_details(
                draft.movie.id,
                &trimmed_title,
                parsed_year,
                &draft.country,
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
