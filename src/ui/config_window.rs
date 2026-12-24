use eframe::egui;

use crate::models::{Collection, Genre, Language, Movie};
use crate::util::format_file_size;
use super::{MovieDbApp, primary_button};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum ConfigTab {
    #[default]
    Collections,
    Genres,
    Languages,
    Folders,
    ApiConfig,
    LibrarySummary,
}

impl ConfigTab {
    const ALL: [Self; 6] = [
        Self::Collections,
        Self::Genres,
        Self::Languages,
        Self::Folders,
        Self::ApiConfig,
        Self::LibrarySummary,
    ];

    const fn label(self) -> &'static str {
        match self {
            Self::Collections => "Collections",
            Self::Genres => "Genres",
            Self::Languages => "Languages",
            Self::Folders => "Folders",
            Self::ApiConfig => "API Config",
            Self::LibrarySummary => "Library Summary",
        }
    }
}

#[derive(Debug, Default)]
pub(in crate::ui) struct ConfigWindowState {
    pub open: bool,
    pub active_tab: ConfigTab,

    pub new_collection_name: String,

    pub new_genre_name: String,
    pub new_language_name: String,

    pub editing_collection_id: Option<i64>,
    pub edit_collection_name: String,
    pub confirm_delete_id: Option<i64>,

    pub editing_genre_id: Option<i64>,
    pub edit_genre_name: String,
    pub confirm_delete_genre_id: Option<i64>,

    pub editing_language_id: Option<i64>,
    pub edit_language_name: String,
    pub confirm_delete_language_id: Option<i64>,

    pub tmdb_api_key_input: String,
    pub saved_api_key: String,
    pub show_api_key: bool,

    pub feedback: Option<(bool, String)>,
}

enum CollectionAction {
    None,
    Create { name: String },
    StartEdit(Collection),
    SaveEdit { id: i64, name: String },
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

enum FolderAction {
    None,
    Add,
    Remove(i64),
}

enum NamedItemAction {
    None,
    Create(String),
    StartEdit { id: i64, name: String },
    SaveEdit { id: i64, name: String },
    CancelEdit,
    RequestDelete(i64),
    ConfirmDelete(i64),
    CancelDelete,
}

impl MovieDbApp {
    pub(super) fn open_config_window(&mut self, tab: ConfigTab) {
        self.config_window.open = true;
        self.config_window.active_tab = tab;
        self.config_window.feedback = None;
        self.config_window.confirm_delete_id = None;
        self.config_window.editing_collection_id = None;
        self.config_window.confirm_delete_genre_id = None;
        self.config_window.editing_genre_id = None;
        self.config_window.confirm_delete_language_id = None;
        self.config_window.editing_language_id = None;
        self.reload_collections();
        self.reload_genres();
        self.reload_languages();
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

    pub(super) fn reload_genres(&mut self) {
        match self.db.list_genres() {
            Ok(genres) => self.genres = genres,
            Err(err) => {
                self.status_message = format!("Error loading genres: {err}");
            }
        }
    }

    pub(super) fn reload_languages(&mut self) {
        match self.db.list_languages() {
            Ok(languages) => self.languages = languages,
            Err(err) => {
                self.status_message = format!("Error loading languages: {err}");
            }
        }
    }

    pub(super) fn reload_api_key(&mut self) {
        match self.db.get_tmdb_api_key() {
            Ok(Some(key)) => {
                self.config_window.saved_api_key = key.clone();
                self.config_window.tmdb_api_key_input = key;
            }
            Ok(None) => {
                self.config_window.saved_api_key.clear();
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

        let viewport_id = egui::ViewportId::from_hash_of("configuration_viewport");
        let viewport_builder = egui::ViewportBuilder::default()
            .with_title("Configuration")
            .with_inner_size([620.0, 520.0])
            .with_min_inner_size([520.0, 420.0]);

        ctx.show_viewport_immediate(viewport_id, viewport_builder, |vp_ctx, class| {
            let mut collection_action = CollectionAction::None;
            let mut genre_action = NamedItemAction::None;
            let mut language_action = NamedItemAction::None;
            let mut folder_action = FolderAction::None;
            let mut api_action = ApiConfigAction::None;
            let mut close_clicked = false;

            if vp_ctx.input(|i| i.viewport().close_requested()) {
                self.config_window.open = false;
            }

            let render_body = |ui: &mut egui::Ui,
                               state: &mut ConfigWindowState,
                               collections: &[Collection],
                               genres: &[Genre],
                               languages: &[Language],
                               all_movies: &[Movie],
                               directories: &[crate::models::WatchedDirectory],
                               duplicate_count: usize,
                               db_path: &std::path::Path,
                               collection_action: &mut CollectionAction,
                               genre_action: &mut NamedItemAction,
                               language_action: &mut NamedItemAction,
                               folder_action: &mut FolderAction,
                               api_action: &mut ApiConfigAction,
                               close_clicked: &mut bool| {
                // Top tab bar
                ui.horizontal_wrapped(|ui| {
                    for tab in ConfigTab::ALL {
                        let selected = state.active_tab == tab;
                        if ui.selectable_label(selected, tab.label()).clicked() && !selected {
                            state.active_tab = tab;
                            state.feedback = None;
                            state.confirm_delete_id = None;
                            state.editing_collection_id = None;
                            state.confirm_delete_genre_id = None;
                            state.editing_genre_id = None;
                            state.confirm_delete_language_id = None;
                            state.editing_language_id = None;
                        }
                    }
                });

                ui.separator();
                ui.add_space(6.0);

                if let Some((is_ok, msg)) = &state.feedback {
                    let color = if *is_ok {
                        egui::Color32::from_rgb(52, 211, 153)
                    } else {
                        egui::Color32::from_rgb(248, 113, 113)
                    };
                    ui.label(egui::RichText::new(msg).color(color));
                    ui.add_space(6.0);
                }

                match state.active_tab {
                    ConfigTab::Collections => {
                        *collection_action =
                            render_collections_tab(ui, collections, state);
                    }
                    ConfigTab::Genres => {
                        let items: Vec<(i64, &str)> =
                            genres.iter().map(|g| (g.id, g.name.as_str())).collect();
                        *genre_action = render_named_list_tab(
                            ui,
                            "Genre",
                            "e.g. Cyberpunk",
                            &items,
                            &mut state.new_genre_name,
                            &mut state.editing_genre_id,
                            &mut state.edit_genre_name,
                            &mut state.confirm_delete_genre_id,
                        );
                    }
                    ConfigTab::Languages => {
                        let items: Vec<(i64, &str)> =
                            languages.iter().map(|l| (l.id, l.name.as_str())).collect();
                        *language_action = render_named_list_tab(
                            ui,
                            "Language",
                            "e.g. Korean",
                            &items,
                            &mut state.new_language_name,
                            &mut state.editing_language_id,
                            &mut state.edit_language_name,
                            &mut state.confirm_delete_language_id,
                        );
                    }
                    ConfigTab::Folders => {
                        *folder_action = render_folders_tab(ui, directories);
                    }
                    ConfigTab::ApiConfig => {
                        *api_action = render_api_config_tab(ui, state);
                    }
                    ConfigTab::LibrarySummary => {
                        render_library_summary_tab(
                            ui,
                            all_movies,
                            directories,
                            collections,
                            duplicate_count,
                            db_path,
                        );
                    }
                }

                ui.add_space(10.0);
                ui.separator();
                ui.add_space(4.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Close").clicked() {
                        *close_clicked = true;
                    }
                });
            };

            if class == egui::ViewportClass::Embedded {
                let mut open = self.config_window.open;
                egui::Window::new("Configuration")
                    .open(&mut open)
                    .collapsible(false)
                    .resizable(false)
                    .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                    .default_width(580.0)
                    .show(vp_ctx, |ui| {
                        render_body(
                            ui,
                            &mut self.config_window,
                            &self.collections,
                            &self.genres,
                            &self.languages,
                            &self.all_movies,
                            &self.directories,
                            self.duplicate_groups.len(),
                            &self.db_path,
                            &mut collection_action,
                            &mut genre_action,
                            &mut language_action,
                            &mut folder_action,
                            &mut api_action,
                            &mut close_clicked,
                        );
                    });
                if !open {
                    self.config_window.open = false;
                }
            } else {
                egui::CentralPanel::default()
                    .frame(
                        egui::Frame::NONE
                            .fill(egui::Color32::from_rgb(20, 24, 34))
                            .inner_margin(egui::Margin::same(16)),
                    )
                    .show(vp_ctx, |ui| {
                        render_body(
                            ui,
                            &mut self.config_window,
                            &self.collections,
                            &self.genres,
                            &self.languages,
                            &self.all_movies,
                            &self.directories,
                            self.duplicate_groups.len(),
                            &self.db_path,
                            &mut collection_action,
                            &mut genre_action,
                            &mut language_action,
                            &mut folder_action,
                            &mut api_action,
                            &mut close_clicked,
                        );
                    });
            }

            if close_clicked {
                self.config_window.open = false;
                vp_ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }

            self.handle_collection_action(collection_action);
            self.handle_genre_action(genre_action);
            self.handle_language_action(language_action);
            self.handle_folder_action(vp_ctx, folder_action);
            self.handle_api_config_action(api_action);
        });
    }

    fn handle_genre_action(&mut self, action: NamedItemAction) {
        match action {
            NamedItemAction::None => {}
            NamedItemAction::Create(name) => match self.db.create_genre(&name) {
                Ok(created) => {
                    self.config_window.new_genre_name.clear();
                    self.config_window.feedback =
                        Some((true, format!("Added genre \"{}\".", created.name)));
                    self.status_message = format!("Added genre \"{}\".", created.name);
                    self.reload_genres();
                }
                Err(err) => {
                    self.config_window.feedback = Some((false, err.to_string()));
                }
            },
            NamedItemAction::StartEdit { id, name } => {
                self.config_window.editing_genre_id = Some(id);
                self.config_window.edit_genre_name = name;
                self.config_window.confirm_delete_genre_id = None;
                self.config_window.feedback = None;
            }
            NamedItemAction::SaveEdit { id, name } => match self.db.update_genre(id, &name) {
                Ok(()) => {
                    self.config_window.editing_genre_id = None;
                    self.config_window.feedback =
                        Some((true, format!("Updated genre \"{}\".", name.trim())));
                    self.status_message = format!("Updated genre \"{}\".", name.trim());
                    self.reload_genres();
                }
                Err(err) => {
                    self.config_window.feedback = Some((false, err.to_string()));
                }
            },
            NamedItemAction::CancelEdit => {
                self.config_window.editing_genre_id = None;
            }
            NamedItemAction::RequestDelete(id) => {
                self.config_window.confirm_delete_genre_id = Some(id);
                self.config_window.editing_genre_id = None;
            }
            NamedItemAction::ConfirmDelete(id) => match self.db.delete_genre(id) {
                Ok(()) => {
                    self.config_window.confirm_delete_genre_id = None;
                    self.config_window.feedback = Some((true, "Deleted genre.".to_string()));
                    self.status_message = "Deleted genre.".to_string();
                    self.reload_genres();
                }
                Err(err) => {
                    self.config_window.feedback = Some((false, err.to_string()));
                }
            },
            NamedItemAction::CancelDelete => {
                self.config_window.confirm_delete_genre_id = None;
            }
        }
    }

    fn handle_language_action(&mut self, action: NamedItemAction) {
        match action {
            NamedItemAction::None => {}
            NamedItemAction::Create(name) => match self.db.create_language(&name) {
                Ok(created) => {
                    self.config_window.new_language_name.clear();
                    self.config_window.feedback =
                        Some((true, format!("Added language \"{}\".", created.name)));
                    self.status_message = format!("Added language \"{}\".", created.name);
                    self.reload_languages();
                }
                Err(err) => {
                    self.config_window.feedback = Some((false, err.to_string()));
                }
            },
            NamedItemAction::StartEdit { id, name } => {
                self.config_window.editing_language_id = Some(id);
                self.config_window.edit_language_name = name;
                self.config_window.confirm_delete_language_id = None;
                self.config_window.feedback = None;
            }
            NamedItemAction::SaveEdit { id, name } => match self.db.update_language(id, &name) {
                Ok(()) => {
                    self.config_window.editing_language_id = None;
                    self.config_window.feedback =
                        Some((true, format!("Updated language \"{}\".", name.trim())));
                    self.status_message = format!("Updated language \"{}\".", name.trim());
                    self.reload_languages();
                }
                Err(err) => {
                    self.config_window.feedback = Some((false, err.to_string()));
                }
            },
            NamedItemAction::CancelEdit => {
                self.config_window.editing_language_id = None;
            }
            NamedItemAction::RequestDelete(id) => {
                self.config_window.confirm_delete_language_id = Some(id);
                self.config_window.editing_language_id = None;
            }
            NamedItemAction::ConfirmDelete(id) => match self.db.delete_language(id) {
                Ok(()) => {
                    self.config_window.confirm_delete_language_id = None;
                    self.config_window.feedback = Some((true, "Deleted language.".to_string()));
                    self.status_message = "Deleted language.".to_string();
                    self.reload_languages();
                }
                Err(err) => {
                    self.config_window.feedback = Some((false, err.to_string()));
                }
            },
            NamedItemAction::CancelDelete => {
                self.config_window.confirm_delete_language_id = None;
            }
        }
    }

    fn handle_folder_action(&mut self, ctx: &egui::Context, action: FolderAction) {
        match action {
            FolderAction::None => {}
            FolderAction::Add => {
                self.add_folder_via_dialog(ctx);
            }
            FolderAction::Remove(id) => {
                self.remove_folder(id);
                self.config_window.feedback =
                    Some((true, "Removed watched folder.".to_string()));
            }
        }
    }

    fn handle_collection_action(&mut self, action: CollectionAction) {
        match action {
            CollectionAction::None => {}
            CollectionAction::Create { name } => {
                match self.db.create_collection(&name) {
                    Ok(created) => {
                        self.config_window.new_collection_name.clear();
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
                self.config_window.confirm_delete_id = None;
                self.config_window.feedback = None;
            }
            CollectionAction::SaveEdit { id, name } => {
                match self.db.update_collection(id, &name) {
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
                        self.config_window.saved_api_key = trimmed.to_string();
                        self.config_window.tmdb_api_key_input = trimmed.to_string();
                        self.config_window.feedback =
                            Some((true, "TMDB API Key saved.".to_string()));
                        self.status_message = "TMDB API Key saved.".to_string();
                    }
                    Err(err) => {
                        self.config_window.feedback = Some((false, err.to_string()));
                    }
                }
            }
            ApiConfigAction::ClearKey => match self.db.set_tmdb_api_key("") {
                Ok(()) => {
                    self.config_window.saved_api_key.clear();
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

fn render_collections_tab(
    ui: &mut egui::Ui,
    collections: &[Collection],
    state: &mut ConfigWindowState,
) -> CollectionAction {
    let mut action = CollectionAction::None;

    ui.label(egui::RichText::new("Add Collection").strong());
    ui.add_space(4.0);

    ui.horizontal(|ui| {
        ui.label("Name:");
        ui.add(
            egui::TextEdit::singleline(&mut state.new_collection_name)
                .hint_text("e.g. Sci-Fi Favorites")
                .desired_width(320.0),
        );
        if primary_button(ui, "Create").clicked() {
            action = CollectionAction::Create {
                name: state.new_collection_name.clone(),
            };
        }
    });

    ui.add_space(12.0);
    ui.separator();
    ui.add_space(8.0);

    ui.label(
        egui::RichText::new(format!("Collections ({})", collections.len())).strong(),
    );
    ui.add_space(6.0);

    if collections.is_empty() {
        ui.label(
            egui::RichText::new("No collections yet.")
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
                    .stroke(egui::Stroke::new(
                        1.0_f32,
                        egui::Color32::from_rgb(44, 52, 70),
                    ))
                    .corner_radius(6.0)
                    .inner_margin(egui::Margin::same(10))
                    .show(ui, |ui| {
                        if is_editing {
                            ui.horizontal(|ui| {
                                ui.label("Name:");
                                ui.add(
                                    egui::TextEdit::singleline(&mut state.edit_collection_name)
                                        .desired_width(280.0),
                                );
                                if primary_button(ui, "Save").clicked() {
                                    action = CollectionAction::SaveEdit {
                                        id: col.id,
                                        name: state.edit_collection_name.clone(),
                                    };
                                }
                                if ui.button("Cancel").clicked() {
                                    action = CollectionAction::CancelEdit;
                                }
                            });
                        } else {
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new(&col.name).strong());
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

#[allow(clippy::too_many_arguments)]
fn render_named_list_tab(
    ui: &mut egui::Ui,
    entity_label: &str,
    hint: &str,
    items: &[(i64, &str)],
    new_name: &mut String,
    editing_id: &mut Option<i64>,
    edit_name: &mut String,
    confirm_delete_id: &mut Option<i64>,
) -> NamedItemAction {
    let mut action = NamedItemAction::None;

    ui.label(egui::RichText::new(format!("Add {entity_label}")).strong());
    ui.add_space(4.0);

    ui.horizontal(|ui| {
        ui.label("Name:");
        ui.add(
            egui::TextEdit::singleline(new_name)
                .hint_text(hint)
                .desired_width(320.0),
        );
        if primary_button(ui, "Add").clicked() {
            action = NamedItemAction::Create(new_name.clone());
        }
    });

    ui.add_space(12.0);
    ui.separator();
    ui.add_space(8.0);

    ui.label(egui::RichText::new(format!("{entity_label}s ({})", items.len())).strong());
    ui.add_space(6.0);

    if items.is_empty() {
        ui.label(
            egui::RichText::new(format!("No {entity_label}s configured yet."))
                .color(egui::Color32::from_rgb(156, 163, 175)),
        );
        return action;
    }

    egui::ScrollArea::vertical()
        .id_salt(("named_list_scroll", entity_label))
        .max_height(260.0)
        .show(ui, |ui| {
            for &(id, name) in items {
                let is_editing = *editing_id == Some(id);
                let is_confirming_delete = *confirm_delete_id == Some(id);

                egui::Frame::NONE
                    .fill(egui::Color32::from_rgb(24, 29, 41))
                    .stroke(egui::Stroke::new(
                        1.0_f32,
                        egui::Color32::from_rgb(44, 52, 70),
                    ))
                    .corner_radius(6.0)
                    .inner_margin(egui::Margin::same(10))
                    .show(ui, |ui| {
                        if is_editing {
                            ui.horizontal(|ui| {
                                ui.label("Name:");
                                ui.add(
                                    egui::TextEdit::singleline(edit_name).desired_width(280.0),
                                );
                                if primary_button(ui, "Save").clicked() {
                                    action = NamedItemAction::SaveEdit {
                                        id,
                                        name: edit_name.clone(),
                                    };
                                }
                                if ui.button("Cancel").clicked() {
                                    action = NamedItemAction::CancelEdit;
                                }
                            });
                        } else {
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new(name).strong());
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if is_confirming_delete {
                                            if ui.button("Cancel").clicked() {
                                                action = NamedItemAction::CancelDelete;
                                            }
                                            if ui
                                                .button(
                                                    egui::RichText::new("Confirm Delete").color(
                                                        egui::Color32::from_rgb(248, 113, 113),
                                                    ),
                                                )
                                                .clicked()
                                            {
                                                action = NamedItemAction::ConfirmDelete(id);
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
                                                action = NamedItemAction::RequestDelete(id);
                                            }
                                            if ui.button("Edit").clicked() {
                                                action = NamedItemAction::StartEdit {
                                                    id,
                                                    name: name.to_string(),
                                                };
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

fn render_folders_tab(
    ui: &mut egui::Ui,
    directories: &[crate::models::WatchedDirectory],
) -> FolderAction {
    let mut action = FolderAction::None;

    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(format!("Watched Folders ({})", directories.len())).strong(),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if primary_button(ui, "+ Add Folder").clicked() {
                action = FolderAction::Add;
            }
        });
    });
    ui.add_space(6.0);

    if directories.is_empty() {
        ui.label(
            egui::RichText::new(
                "No folders configured yet. Add a folder to automatically scan for .mp4, .avi, and .mkv files.",
            )
            .color(egui::Color32::from_rgb(156, 163, 175)),
        );
        return action;
    }

    egui::ScrollArea::vertical()
        .max_height(300.0)
        .show(ui, |ui| {
            for dir in directories {
                egui::Frame::NONE
                    .fill(egui::Color32::from_rgb(24, 29, 41))
                    .stroke(egui::Stroke::new(
                        1.0_f32,
                        egui::Color32::from_rgb(44, 52, 70),
                    ))
                    .corner_radius(6.0)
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
                                                egui::Color32::from_rgb(248, 113, 113),
                                            ),
                                        )
                                        .clicked()
                                    {
                                        action = FolderAction::Remove(dir.id);
                                    }
                                },
                            );
                        });
                    });
                ui.add_space(6.0);
            }
        });

    action
}

fn render_api_config_tab(ui: &mut egui::Ui, state: &mut ConfigWindowState) -> ApiConfigAction {
    let mut action = ApiConfigAction::None;
    let is_configured = !state.saved_api_key.is_empty();

    ui.label(egui::RichText::new("TMDB API Key").strong());
    ui.add_space(4.0);

    let (status_text, status_color) = if is_configured {
        ("Status: Configured", egui::Color32::from_rgb(52, 211, 153))
    } else {
        ("Status: Not configured", egui::Color32::from_rgb(156, 163, 175))
    };
    ui.label(egui::RichText::new(status_text).small().color(status_color));
    ui.add_space(8.0);

    ui.horizontal(|ui| {
        ui.label("API Key:");
        ui.add(
            egui::TextEdit::singleline(&mut state.tmdb_api_key_input)
                .password(!state.show_api_key)
                .hint_text("Enter TMDB API key...")
                .desired_width(360.0),
        );
        ui.checkbox(&mut state.show_api_key, "Show");
    });

    ui.add_space(10.0);
    ui.horizontal(|ui| {
        if primary_button(ui, "Save API Key").clicked() {
            action = ApiConfigAction::SaveKey(state.tmdb_api_key_input.clone());
        }
        if is_configured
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
    let mut avi_count = 0usize;
    let mut mkv_count = 0usize;
    for m in all_movies {
        match m.extension.to_ascii_lowercase().as_str() {
            "mp4" => mp4_count += 1,
            "avi" => avi_count += 1,
            "mkv" => mkv_count += 1,
            _ => {}
        }
    }

    ui.label(egui::RichText::new("Movie Library Summary").strong());
    ui.add_space(8.0);

    egui::Grid::new("library_summary_grid")
        .num_columns(2)
        .striped(true)
        .spacing([24.0, 8.0])
        .show(ui, |ui| {
            summary_row(ui, "Total Movies", &total_movies.to_string());
            summary_row(
                ui,
                "Watched / Unwatched",
                &format!("{watched_count} watched / {unwatched_count} unwatched"),
            );
            summary_row(ui, "Total Storage Size", &format_file_size(total_size));
            summary_row(ui, "Watched Folders", &directories.len().to_string());
            summary_row(ui, "Collections", &collections.len().to_string());
            summary_row(
                ui,
                "TMDB Matched",
                &format!("{tmdb_matched_count} of {total_movies}"),
            );
            summary_row(ui, "Duplicate Groups", &duplicate_group_count.to_string());
            summary_row(ui, "Missing Files", &missing_count.to_string());
            summary_row(
                ui,
                "Formats",
                &format!("MP4: {mp4_count}  •  AVI: {avi_count}  •  MKV: {mkv_count}"),
            );
            summary_row(ui, "Database Path", db_path.to_string_lossy().as_ref());
        });
}

fn summary_row(ui: &mut egui::Ui, label: &str, value: &str) {
    ui.label(
        egui::RichText::new(label).color(egui::Color32::from_rgb(156, 163, 175)),
    );
    ui.label(egui::RichText::new(value).strong());
    ui.end_row();
}
