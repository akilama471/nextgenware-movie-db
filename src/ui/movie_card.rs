use eframe::egui;

use crate::models::Movie;
use crate::util::{
    format_added_date, format_file_size, open_movie_file, path_to_file_uri, reveal_in_explorer,
};
use super::modals::DetailDraft;
use super::{MovieDbApp, primary_button};

const CARD_BODY_HEIGHT: f32 = 88.0;

impl MovieDbApp {
    pub(super) fn render_main_content(&mut self, ctx: &egui::Context) {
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
                let thumb_height = (card_width * 9.0 / 16.0).round();
                let row_height = thumb_height + CARD_BODY_HEIGHT + spacing;
                let total_rows = self.movies.len().div_ceil(cols);

                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show_rows(ui, row_height, total_rows, |ui, row_range| {
                        for row_idx in row_range {
                            let start = row_idx * cols;
                            let end = (start + cols).min(self.movies.len());
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = spacing;
                                for movie in &self.movies[start..end] {
                                    render_movie_card(
                                        ui,
                                        movie,
                                        card_width,
                                        thumb_height,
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
                country: movie.country.clone(),
                notes: movie.notes.clone(),
                movie,
            });
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn render_movie_card(
    ui: &mut egui::Ui,
    movie: &Movie,
    card_width: f32,
    thumb_height: f32,
    play_path: &mut Option<String>,
    reveal_path: &mut Option<String>,
    toggle_watched: &mut Option<(i64, bool)>,
    inspect_movie: &mut Option<Movie>,
) {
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
                        ui.set_min_height(CARD_BODY_HEIGHT - 20.0);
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
