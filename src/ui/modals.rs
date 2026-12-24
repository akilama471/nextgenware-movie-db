use std::path::PathBuf;

use eframe::egui;

use crate::db::IndividualMovieInput;
use crate::models::Movie;
use crate::scanner::{ExtractedMovieMetadata, spawn_single_thumbnail_job};
use crate::util::{
    format_added_date, format_file_size, open_movie_file, reveal_in_explorer,
};
use super::{MovieDbApp, primary_button};

pub(super) struct AddMovieDraft {
    pub meta: ExtractedMovieMetadata,
    pub title: String,
    pub year_text: String,
    pub country: String,
}

impl AddMovieDraft {
    pub(super) fn from_extracted(meta: ExtractedMovieMetadata) -> Self {
        Self {
            title: meta.title.clone(),
            year_text: meta.year.map(|y| y.to_string()).unwrap_or_default(),
            country: meta.country.clone(),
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

        egui::Window::new("Add Movie")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .default_width(480.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("Selected File").strong());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Change File...").clicked() {
                            change_file_clicked = true;
                        }
                    });
                });
                ui.label(
                    egui::RichText::new(&draft.meta.file_path)
                        .small()
                        .color(egui::Color32::from_rgb(156, 163, 175)),
                );
                ui.add_space(10.0);

                ui.label("Movie Name");
                ui.add(egui::TextEdit::singleline(&mut draft.title).desired_width(f32::INFINITY));
                ui.add_space(8.0);

                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label("Year");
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
                ui.add_space(10.0);

                egui::Frame::NONE
                    .fill(egui::Color32::from_rgb(15, 19, 28))
                    .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(38, 45, 61)))
                    .corner_radius(8.0)
                    .inner_margin(egui::Margin::same(10))
                    .show(ui, |ui| {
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

                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let can_save = !draft.title.trim().is_empty();
                        if ui
                            .add_enabled(
                                can_save,
                                egui::Button::new(
                                    egui::RichText::new("Add Movie").color(egui::Color32::WHITE),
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
            self.pick_movie_file_for_add();
            return;
        }

        if save_clicked {
            let trimmed_title = draft.title.trim().to_string();
            let parsed_year = draft.year_text.trim().parse::<i32>().ok();
            let input = IndividualMovieInput {
                title: trimmed_title.clone(),
                year: parsed_year,
                country: draft.country.trim().to_string(),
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

                ui.label("Country");
                ui.add(
                    egui::TextEdit::singleline(&mut draft.country)
                        .hint_text("e.g. USA")
                        .desired_width(f32::INFINITY),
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
