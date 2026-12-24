use eframe::egui;

use crate::models::{Collection, Movie};
use crate::util::format_file_size;
use super::{MovieDbApp, primary_button};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum ConfigTab {
    #[default]
    Collections,
    ApiConfig,
    LibrarySummary,
}

impl ConfigTab {
    const ALL: [Self; 3] = [Self::Collections, Self::ApiConfig, Self::LibrarySummary];

    const fn label(self) -> &'static str {
        match self {
            Self::Collections => "Collections",
            Self::ApiConfig => "API Config",
            Self::LibrarySummary => "Library Summary",
        }
    }
}

#[derive(Debug, Default)]
pub(super) struct ConfigWindowState {
    pub open: bool,
    pub active_tab: ConfigTab,

    pub new_collection_name: String,
    pub new_collection_desc: String,

    pub editing_collection_id: Option<i64>,
    pub edit_collection_name: String,
    pub edit_collection_desc: String,
    pub confirm_delete_id: Option<i64>,

    pub tmdb_api_key_input: String,
    pub show_api_key: bool,
    pub has_saved_api_key: bool,

    pub feedback: Option<(bool, String)>,
}

enum CollectionAction {
    None,
    Create { name: String, desc: String },
    StartEdit(Collection),
    SaveEdit { id: i64, name: String, desc: String },
    CancelEdit,
    RequestDelete(i64),
    ConfirmDelete(i64),
    CancelDelete,
}

enum ApiConfigAction {
    None,
    SaveKey(String),
    ClearKey,
}

impl MovieDbApp {
    pub(super) fn open_config_window(&mut self, tab: ConfigTab) {
        self.config_window.open = true;
        self.config_window.active_tab = tab;
        self.config_window.feedback = None;
        self.config_window.confirm_delete_id = None;
        self.reload_collections();
        self.reload_api_key();
    }

    pub(super) fn reload_collections(&mut self) {
        match self.db.list_collections() {
            Ok(collections) => self.collections = collections,
            Err(err) => {
                self.status_message = format!("Error loading collections: {err}");
            }
        }
    }

    pub(super) fn reload_api_key(&mut self) {
        match self.db.get_tmdb_api_key() {
            Ok(Some(key)) => {
                self.config_window.has_saved_api_key = true;
                self.config_window.tmdb_api_key_input = key;
            }
            Ok(None) => {
                self.config_window.has_saved_api_key = false;
                self.config_window.tmdb_api_key_input.clear();
            }
            Err(err) => {
                self.status_message = format!("Error loading TMDB API key: {err}");
            }
        }
    }

    pub(super) fn render_config_window(&mut self, ctx: &egui::Context) {
        if !self.config_window.open {
            return;
        }

        let mut open = self.config_window.open;
        let mut collection_action = CollectionAction::None;
        let mut api_action = ApiConfigAction::None;

        egui::Window::new("Configuration")
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .default_size([680.0, 500.0])
            .min_size([560.0, 400.0])
            .show(ctx, |ui| {
                // Tab bar
                render_tab_bar(ui, &mut self.config_window.active_tab, &mut self.config_window.feedback);
                ui.add_space(10.0);

                // Feedback banner
                if let Some((is_ok, msg)) = &self.config_window.feedback {
                    render_feedback_banner(ui, *is_ok, msg);
                    ui.add_space(8.0);
                }

                match self.config_window.active_tab {
                    ConfigTab::Collections => {
                        collection_action = render_collections_tab(
                            ui,
                            &self.collections,
                            &mut self.config_window,
                        );
                    }
                    ConfigTab::ApiConfig => {
                        api_action = render_api_config_tab(ui, &mut self.config_window);
                    }
                    ConfigTab::LibrarySummary => {
                        render_library_summary_tab(
                            ui,
                            &self.all_movies,
                            &self.directories,
                            &self.collections,
                            self.duplicate_groups.len(),
                            &self.db_path,
                        );
                    }
                }

                ui.add_space(10.0);
                ui.separator();
                ui.add_space(6.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Close").clicked() {
                        self.config_window.open = false;
                    }
                });
            });

        if !open {
            self.config_window.open = false;
        }

        self.handle_collection_action(collection_action);
        self.handle_api_config_action(api_action);
    }

    fn handle_collection_action(&mut self, action: CollectionAction) {
        match action {
            CollectionAction::None => {}
            CollectionAction::Create { name, desc } => {
                match self.db.create_collection(&name, &desc) {
                    Ok(created) => {
                        self.config_window.new_collection_name.clear();
                        self.config_window.new_collection_desc.clear();
                        self.config_window.feedback = Some((
                            true,
                            format!("Created collection \"{}\".", created.name),
                        ));
                        self.status_message = format!("Created collection \"{}\".", created.name);
                        self.reload_collections();
                    }
                    Err(err) => {
                        self.config_window.feedback = Some((false, err.to_string()));
                    }
                }
            }
            CollectionAction::StartEdit(col) => {
                self.config_window.editing_collection_id = Some(col.id);
                self.config_window.edit_collection_name = col.name;
                self.config_window.edit_collection_desc = col.description;
                self.config_window.confirm_delete_id = None;
                self.config_window.feedback = None;
            }
            CollectionAction::SaveEdit { id, name, desc } => {
                match self.db.update_collection(id, &name, &desc) {
                    Ok(()) => {
                        self.config_window.editing_collection_id = None;
                        self.config_window.feedback =
                            Some((true, format!("Updated collection \"{}\".", name.trim())));
                        self.status_message = format!("Updated collection \"{}\".", name.trim());
                        self.reload_collections();
                    }
                    Err(err) => {
                        self.config_window.feedback = Some((false, err.to_string()));
                    }
                }
            }
            CollectionAction::CancelEdit => {
                self.config_window.editing_collection_id = None;
            }
            CollectionAction::RequestDelete(id) => {
                self.config_window.confirm_delete_id = Some(id);
                self.config_window.editing_collection_id = None;
            }
            CollectionAction::ConfirmDelete(id) => match self.db.delete_collection(id) {
                Ok(()) => {
                    self.config_window.confirm_delete_id = None;
                    self.config_window.feedback = Some((true, "Deleted collection.".to_string()));
                    self.status_message = "Deleted collection.".to_string();
                    self.reload_collections();
                }
                Err(err) => {
                    self.config_window.feedback = Some((false, err.to_string()));
                }
            },
            CollectionAction::CancelDelete => {
                self.config_window.confirm_delete_id = None;
            }
        }
    }

    fn handle_api_config_action(&mut self, action: ApiConfigAction) {
        match action {
            ApiConfigAction::None => {}
            ApiConfigAction::SaveKey(key) => {
                let trimmed = key.trim();
                if trimmed.is_empty() {
                    self.config_window.feedback =
                        Some((false, "TMDB API Key cannot be empty.".to_string()));
                    return;
                }
                match self.db.set_tmdb_api_key(trimmed) {
                    Ok(()) => {
                        self.config_window.has_saved_api_key = true;
                        self.config_window.tmdb_api_key_input = trimmed.to_string();
                        self.config_window.feedback =
                            Some((true, "TMDB API Key saved.".to_string()));
                        self.status_message = "TMDB API Key updated.".to_string();
                    }
                    Err(err) => {
                        self.config_window.feedback = Some((false, err.to_string()));
                    }
                }
            }
            ApiConfigAction::ClearKey => match self.db.set_tmdb_api_key("") {
                Ok(()) => {
                    self.config_window.has_saved_api_key = false;
                    self.config_window.tmdb_api_key_input.clear();
                    self.config_window.feedback =
                        Some((true, "TMDB API Key cleared.".to_string()));
                    self.status_message = "TMDB API Key cleared.".to_string();
                }
                Err(err) => {
                    self.config_window.feedback = Some((false, err.to_string()));
                }
            },
        }
    }
}

fn render_tab_bar(
    ui: &mut egui::Ui,
    active_tab: &mut ConfigTab,
    feedback: &mut Option<(bool, String)>,
) {
    egui::Frame::NONE
        .fill(egui::Color32::from_rgb(15, 19, 28))
        .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(42, 49, 68)))
        .corner_radius(8.0)
        .inner_margin(egui::Margin::same(4))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for tab in ConfigTab::ALL {
                    let selected = *active_tab == tab;
                    let fill = if selected {
                        egui::Color32::from_rgb(79, 70, 229)
                    } else {
                        egui::Color32::TRANSPARENT
                    };
                    let text_color = if selected {
                        egui::Color32::WHITE
                    } else {
                        egui::Color32::from_rgb(156, 163, 175)
                    };
                    let resp = ui.add(
                        egui::Button::new(egui::RichText::new(tab.label()).color(text_color))
                            .fill(fill)
                            .corner_radius(6.0),
                    );
                    if resp.clicked() && !selected {
                        *active_tab = tab;
                        *feedback = None;
                    }
                }
            });
        });
}

fn render_feedback_banner(ui: &mut egui::Ui, is_ok: bool, msg: &str) {
    let (bg, border, text) = if is_ok {
        (
            egui::Color32::from_rgba_unmultiplied(16, 185, 129, 24),
            egui::Color32::from_rgba_unmultiplied(16, 185, 129, 90),
            egui::Color32::from_rgb(110, 231, 183),
        )
    } else {
        (
            egui::Color32::from_rgba_unmultiplied(239, 68, 68, 24),
            egui::Color32::from_rgba_unmultiplied(239, 68, 68, 90),
            egui::Color32::from_rgb(252, 165, 165),
        )
    };
    egui::Frame::NONE
        .fill(bg)
        .stroke(egui::Stroke::new(1.0_f32, border))
        .corner_radius(6.0)
        .inner_margin(egui::Margin::symmetric(10, 6))
        .show(ui, |ui| {
            ui.label(egui::RichText::new(msg).small().color(text));
        });
}

fn render_collections_tab(
    ui: &mut egui::Ui,
    collections: &[Collection],
    state: &mut ConfigWindowState,
) -> CollectionAction {
    let mut action = CollectionAction::None;

    // Create Collection card
    egui::Frame::NONE
        .fill(egui::Color32::from_rgb(24, 29, 41))
        .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(44, 52, 70)))
        .corner_radius(8.0)
        .inner_margin(egui::Margin::same(12))
        .show(ui, |ui| {
            ui.label(egui::RichText::new("Create New Collection").strong());
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label("Name:");
                ui.add(
                    egui::TextEdit::singleline(&mut state.new_collection_name)
                        .hint_text("e.g. Sci-Fi Favorites")
                        .desired_width(200.0),
                );
                ui.label("Description:");
                ui.add(
                    egui::TextEdit::singleline(&mut state.new_collection_desc)
                        .hint_text("Optional description")
                        .desired_width(f32::INFINITY),
                );
            });
            ui.add_space(8.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let can_create = !state.new_collection_name.trim().is_empty();
                if ui
                    .add_enabled(
                        can_create,
                        egui::Button::new(
                            egui::RichText::new("+ Create Collection").color(egui::Color32::WHITE),
                        )
                        .fill(egui::Color32::from_rgb(79, 70, 229)),
                    )
                    .clicked()
                {
                    action = CollectionAction::Create {
                        name: state.new_collection_name.clone(),
                        desc: state.new_collection_desc.clone(),
                    };
                }
            });
        });

    ui.add_space(10.0);
    ui.label(
        egui::RichText::new(format!("Existing Collections ({})", collections.len())).strong(),
    );
    ui.add_space(6.0);

    if collections.is_empty() {
        ui.label(
            egui::RichText::new("No collections created yet. Use the form above to add one.")
                .color(egui::Color32::from_rgb(156, 163, 175)),
        );
        return action;
    }

    egui::ScrollArea::vertical()
        .max_height(240.0)
        .show(ui, |ui| {
            for col in collections {
                let is_editing = state.editing_collection_id == Some(col.id);
                let is_confirming_delete = state.confirm_delete_id == Some(col.id);

                egui::Frame::NONE
                    .fill(egui::Color32::from_rgb(24, 29, 41))
                    .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(44, 52, 70)))
                    .corner_radius(8.0)
                    .inner_margin(egui::Margin::same(10))
                    .show(ui, |ui| {
                        if is_editing {
                            ui.horizontal(|ui| {
                                ui.label("Name:");
                                ui.add(
                                    egui::TextEdit::singleline(&mut state.edit_collection_name)
                                        .desired_width(180.0),
                                );
                                ui.label("Desc:");
                                ui.add(
                                    egui::TextEdit::singleline(&mut state.edit_collection_desc)
                                        .desired_width(f32::INFINITY),
                                );
                            });
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                if primary_button(ui, "Save").clicked() {
                                    action = CollectionAction::SaveEdit {
                                        id: col.id,
                                        name: state.edit_collection_name.clone(),
                                        desc: state.edit_collection_desc.clone(),
                                    };
                                }
                                if ui.button("Cancel").clicked() {
                                    action = CollectionAction::CancelEdit;
                                }
                            });
                        } else {
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.horizontal(|ui| {
                                        ui.label(egui::RichText::new(&col.name).strong());
                                        let count_label = if col.movie_count == 1 {
                                            "1 movie".to_string()
                                        } else {
                                            format!("{} movies", col.movie_count)
                                        };
                                        ui.label(
                                            egui::RichText::new(format!("({count_label})"))
                                                .small()
                                                .color(egui::Color32::from_rgb(156, 163, 175)),
                                        );
                                    });
                                    if !col.description.is_empty() {
                                        ui.label(
                                            egui::RichText::new(&col.description)
                                                .small()
                                                .color(egui::Color32::from_rgb(156, 163, 175)),
                                        );
                                    }
                                });

                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if is_confirming_delete {
                                            if ui.button("Cancel").clicked() {
                                                action = CollectionAction::CancelDelete;
                                            }
                                            if ui
                                                .button(
                                                    egui::RichText::new("Confirm Delete").color(
                                                        egui::Color32::from_rgb(248, 113, 113),
                                                    ),
                                                )
                                                .clicked()
                                            {
                                                action = CollectionAction::ConfirmDelete(col.id);
                                            }
                                        } else {
                                            if ui
                                                .button(
                                                    egui::RichText::new("Delete").color(
                                                        egui::Color32::from_rgb(248, 113, 113),
                                                    ),
                                                )
                                                .clicked()
                                            {
                                                action = CollectionAction::RequestDelete(col.id);
                                            }
                                            if ui.button("Edit").clicked() {
                                                action = CollectionAction::StartEdit(col.clone());
                                            }
                                        }
                                    },
                                );
                            });
                        }
                    });
                ui.add_space(6.0);
            }
        });

    action
}

fn render_api_config_tab(
    ui: &mut egui::Ui,
    state: &mut ConfigWindowState,
) -> ApiConfigAction {
    let mut action = ApiConfigAction::None;

    egui::Frame::NONE
        .fill(egui::Color32::from_rgb(24, 29, 41))
        .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(44, 52, 70)))
        .corner_radius(8.0)
        .inner_margin(egui::Margin::same(14))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("TMDB API Configuration").strong().size(15.0));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let (badge_text, badge_color) = if state.has_saved_api_key {
                        ("Configured", egui::Color32::from_rgb(52, 211, 153))
                    } else {
                        ("Not Configured", egui::Color32::from_rgb(156, 163, 175))
                    };
                    ui.label(egui::RichText::new(badge_text).small().color(badge_color));
                });
            });

            ui.add_space(6.0);
            ui.label(
                egui::RichText::new(
                    "Set your The Movie Database (TMDB) API key. The key is stored locally in the SQLite database.",
                )
                .small()
                .color(egui::Color32::from_rgb(156, 163, 175)),
            );

            ui.add_space(12.0);
            ui.label("TMDB API Key");
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut state.tmdb_api_key_input)
                        .password(!state.show_api_key)
                        .hint_text("Enter your TMDB API key...")
                        .desired_width(420.0),
                );
                let toggle_label = if state.show_api_key { "Hide" } else { "Show" };
                if ui.button(toggle_label).clicked() {
                    state.show_api_key = !state.show_api_key;
                }
            });

            ui.add_space(12.0);
            ui.horizontal(|ui| {
                if primary_button(ui, "Save API Key").clicked() {
                    action = ApiConfigAction::SaveKey(state.tmdb_api_key_input.clone());
                }
                if state.has_saved_api_key
                    && ui
                        .button(
                            egui::RichText::new("Clear Key")
                                .color(egui::Color32::from_rgb(248, 113, 113)),
                        )
                        .clicked()
                {
                    action = ApiConfigAction::ClearKey;
                }
            });
        });

    action
}

fn render_library_summary_tab(
    ui: &mut egui::Ui,
    all_movies: &[Movie],
    directories: &[crate::models::WatchedDirectory],
    collections: &[Collection],
    duplicate_group_count: usize,
    db_path: &std::path::Path,
) {
    let total_movies = all_movies.len();
    let watched_count = all_movies.iter().filter(|m| m.watched).count();
    let unwatched_count = total_movies.saturating_sub(watched_count);
    let missing_count = all_movies.iter().filter(|m| m.is_missing).count();
    let tmdb_matched_count = all_movies.iter().filter(|m| m.tmdb_id.is_some()).count();
    let total_size: i64 = all_movies.iter().map(|m| m.file_size).sum();

    let mut mp4_count = 0usize;
    let mut mp4_size = 0i64;
    let mut avi_count = 0usize;
    let mut avi_size = 0i64;
    let mut mkv_count = 0usize;
    let mut mkv_size = 0i64;

    for m in all_movies {
        match m.extension.to_ascii_lowercase().as_str() {
            "mp4" => {
                mp4_count += 1;
                mp4_size += m.file_size;
            }
            "avi" => {
                avi_count += 1;
                avi_size += m.file_size;
            }
            "mkv" => {
                mkv_count += 1;
                mkv_size += m.file_size;
            }
            _ => {}
        }
    }

    let watched_pct = if total_movies == 0 {
        0.0_f32
    } else {
        (watched_count as f32 / total_movies as f32) * 100.0_f32
    };

    egui::ScrollArea::vertical()
        .max_height(340.0)
        .show(ui, |ui| {
            ui.columns(3, |cols| {
                summary_stat_card(
                    &mut cols[0],
                    "Total Movies",
                    &total_movies.to_string(),
                    &format_file_size(total_size),
                );
                summary_stat_card(
                    &mut cols[1],
                    "Watched",
                    &watched_count.to_string(),
                    &format!("{watched_pct:.0}% watched ({unwatched_count} unwatched)"),
                );
                summary_stat_card(
                    &mut cols[2],
                    "Collections",
                    &collections.len().to_string(),
                    &format!("{} watched folder(s)", directories.len()),
                );
            });

            ui.add_space(8.0);

            ui.columns(3, |cols| {
                summary_stat_card(
                    &mut cols[0],
                    "TMDB Matched",
                    &tmdb_matched_count.to_string(),
                    &format!(
                        "{} unmatched",
                        total_movies.saturating_sub(tmdb_matched_count)
                    ),
                );
                summary_stat_card(
                    &mut cols[1],
                    "Duplicates",
                    &duplicate_group_count.to_string(),
                    "duplicate group(s)",
                );
                summary_stat_card(
                    &mut cols[2],
                    "Missing Files",
                    &missing_count.to_string(),
                    if missing_count == 0 {
                        "all files present"
                    } else {
                        "files not found on disk"
                    },
                );
            });

            ui.add_space(10.0);

            egui::Frame::NONE
                .fill(egui::Color32::from_rgb(24, 29, 41))
                .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(44, 52, 70)))
                .corner_radius(8.0)
                .inner_margin(egui::Margin::same(12))
                .show(ui, |ui| {
                    ui.label(egui::RichText::new("Format Breakdown").strong());
                    ui.add_space(6.0);
                    ui.columns(3, |cols| {
                        format_breakdown_item(&mut cols[0], "MP4", mp4_count, mp4_size);
                        format_breakdown_item(&mut cols[1], "AVI", avi_count, avi_size);
                        format_breakdown_item(&mut cols[2], "MKV", mkv_count, mkv_size);
                    });
                });

            ui.add_space(8.0);

            egui::Frame::NONE
                .fill(egui::Color32::from_rgb(24, 29, 41))
                .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(44, 52, 70)))
                .corner_radius(8.0)
                .inner_margin(egui::Margin::same(10))
                .show(ui, |ui| {
                    ui.label(egui::RichText::new("SQLite Database Path").strong());
                    ui.label(
                        egui::RichText::new(db_path.to_string_lossy().as_ref())
                            .small()
                            .color(egui::Color32::from_rgb(156, 163, 175)),
                    );
                });
        });
}

fn summary_stat_card(ui: &mut egui::Ui, title: &str, value: &str, subtitle: &str) {
    egui::Frame::NONE
        .fill(egui::Color32::from_rgb(24, 29, 41))
        .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(44, 52, 70)))
        .corner_radius(8.0)
        .inner_margin(egui::Margin::same(10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                egui::RichText::new(title)
                    .small()
                    .color(egui::Color32::from_rgb(156, 163, 175)),
            );
            ui.label(egui::RichText::new(value).strong().size(20.0));
            ui.label(
                egui::RichText::new(subtitle)
                    .small()
                    .color(egui::Color32::from_rgb(156, 163, 175)),
            );
        });
}

fn format_breakdown_item(ui: &mut egui::Ui, label: &str, count: usize, size: i64) {
    ui.vertical(|ui| {
        ui.label(egui::RichText::new(label).strong());
        ui.label(
            egui::RichText::new(format!("{count} file(s) • {}", format_file_size(size)))
                .small()
                .color(egui::Color32::from_rgb(156, 163, 175)),
        );
    });
}
