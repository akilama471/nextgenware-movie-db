use eframe::egui;

use crate::tmdb::MovieSearchResult;

/// Reusable UI state for displaying `scrape_tmdb_search` results.
pub(super) struct TmdbSearchState {
    pub query: String,
    pub searching: bool,
    pub results: Vec<MovieSearchResult>,
    pub error: Option<String>,
    pub selected_tmdb_id: Option<String>,
}

impl TmdbSearchState {
    pub(super) fn with_query(query: String) -> Self {
        Self {
            query,
            searching: false,
            results: Vec::new(),
            error: None,
            selected_tmdb_id: None,
        }
    }
}

/// Action emitted by `render_tmdb_search_panel`.
pub(super) enum TmdbSearchAction {
    None,
    Search(String),
    Selected(MovieSearchResult),
}

/// Renders a reusable TMDB search bar and scrollable card list for `scrape_tmdb_search` results.
/// Double-clicking any result card emits `TmdbSearchAction::Selected`.
pub(super) fn render_tmdb_search_panel(
    ui: &mut egui::Ui,
    state: &mut TmdbSearchState,
    max_height: f32,
) -> TmdbSearchAction {
    let mut action = TmdbSearchAction::None;

    egui::Frame::NONE
        .fill(egui::Color32::from_rgb(18, 23, 34))
        .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(44, 52, 70)))
        .corner_radius(8.0)
        .inner_margin(egui::Margin::same(10))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("TMDB Search Results").strong());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        egui::RichText::new("Double-click item to select")
                            .small()
                            .color(egui::Color32::from_rgb(148, 163, 184)),
                    );
                });
            });
            ui.add_space(6.0);

            ui.horizontal(|ui| {
                let search_edit = ui.add(
                    egui::TextEdit::singleline(&mut state.query)
                        .hint_text("Search TMDB by title...")
                        .desired_width((ui.available_width() - 96.0).max(120.0)),
                );
                let enter_pressed =
                    search_edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));

                let btn_label = if state.searching {
                    "Searching..."
                } else {
                    "Search"
                };
                let can_search = !state.searching && !state.query.trim().is_empty();
                let clicked = ui
                    .add_enabled(can_search, egui::Button::new(btn_label))
                    .clicked();

                if can_search && (clicked || enter_pressed) {
                    action = TmdbSearchAction::Search(state.query.trim().to_string());
                }
            });

            if let Some(err) = &state.error {
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(err)
                        .small()
                        .color(egui::Color32::from_rgb(248, 113, 113)),
                );
            } else if state.searching && state.results.is_empty() {
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(
                        egui::RichText::new("Searching themoviedb.org...")
                            .small()
                            .color(egui::Color32::from_rgb(156, 163, 175)),
                    );
                });
            }

            if !state.results.is_empty() {
                ui.add_space(6.0);
                egui::ScrollArea::vertical()
                    .max_height(max_height)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        for result in &state.results {
                            let is_selected = state.selected_tmdb_id.is_some()
                                && state.selected_tmdb_id == result.tmdb_id;

                            let (bg, border) = if is_selected {
                                (
                                    egui::Color32::from_rgba_unmultiplied(79, 70, 229, 36),
                                    egui::Color32::from_rgb(129, 140, 248),
                                )
                            } else {
                                (
                                    egui::Color32::from_rgb(24, 30, 44),
                                    egui::Color32::from_rgb(44, 52, 70),
                                )
                            };

                            let card_resp = egui::Frame::NONE
                                .fill(bg)
                                .stroke(egui::Stroke::new(1.0_f32, border))
                                .corner_radius(6.0)
                                .inner_margin(egui::Margin::same(8))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        let header = match result.year {
                                            Some(y) => format!("{} ({y})", result.title),
                                            None => result.title.clone(),
                                        };
                                        ui.label(egui::RichText::new(header).strong());

                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if let Some(tid) = &result.tmdb_id {
                                                    ui.label(
                                                        egui::RichText::new(tid)
                                                            .small()
                                                            .color(egui::Color32::from_rgb(
                                                                165, 180, 252,
                                                            )),
                                                    );
                                                }
                                            },
                                        );
                                    });

                                    if !result.description.is_empty() {
                                        ui.add_space(2.0);
                                        ui.label(
                                            egui::RichText::new(&result.description)
                                                .small()
                                                .color(egui::Color32::from_rgb(156, 163, 175)),
                                        );
                                    }
                                })
                                .response
                                .interact(egui::Sense::click())
                                .on_hover_text("Double-click to select this TMDB movie");

                            if card_resp.double_clicked() {
                                action = TmdbSearchAction::Selected(result.clone());
                            }

                            ui.add_space(6.0);
                        }
                    });
            }
        });

    action
}
