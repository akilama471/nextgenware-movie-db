use eframe::egui;

use crate::models::{Collection, Movie};
use crate::util::format_file_size;
use super::{MovieDbApp, primary_button};

const BG_WINDOW: egui::Color32 = egui::Color32::from_rgb(20, 24, 34);
const BG_SIDEBAR: egui::Color32 = egui::Color32::from_rgb(15, 19, 28);
const BG_CARD: egui::Color32 = egui::Color32::from_rgb(26, 31, 44);
const BG_INPUT: egui::Color32 = egui::Color32::from_rgb(14, 18, 27);
const BORDER_SUBTLE: egui::Color32 = egui::Color32::from_rgb(44, 52, 70);
const ACCENT: egui::Color32 = egui::Color32::from_rgb(99, 102, 241);
const TEXT_PRIMARY: egui::Color32 = egui::Color32::from_rgb(241, 245, 249);
const TEXT_MUTED: egui::Color32 = egui::Color32::from_rgb(156, 163, 175);
const COLOR_GREEN: egui::Color32 = egui::Color32::from_rgb(16, 185, 129);
const COLOR_AMBER: egui::Color32 = egui::Color32::from_rgb(245, 158, 11);
const COLOR_RED: egui::Color32 = egui::Color32::from_rgb(248, 113, 113);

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

    const fn subtitle(self) -> &'static str {
        match self {
            Self::Collections => "Organize your movies into custom collections",
            Self::ApiConfig => "Configure your TMDB API key for metadata & posters",
            Self::LibrarySummary => "Overview of your indexed movies, formats, and storage",
        }
    }
}

#[derive(Debug, Default)]
pub(in crate::ui) struct ConfigWindowState {
    pub open: bool,
    pub active_tab: ConfigTab,

    pub show_create_form: bool,
    pub new_collection_name: String,
    pub new_collection_desc: String,

    pub editing_collection_id: Option<i64>,
    pub edit_collection_name: String,
    pub edit_collection_desc: String,
    pub confirm_delete_id: Option<i64>,

    pub tmdb_api_key_input: String,
    pub saved_api_key: String,
    pub show_api_key: bool,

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
        self.config_window.editing_collection_id = None;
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

        // Dimmed backdrop behind the modal window
        let screen_rect = ctx.screen_rect();
        egui::Area::new(egui::Id::new("config_modal_backdrop"))
            .order(egui::Order::Middle)
            .fixed_pos(screen_rect.min)
            .show(ctx, |ui| {
                ui.allocate_rect(screen_rect, egui::Sense::click());
                ui.painter().rect_filled(
                    screen_rect,
                    0.0_f32,
                    egui::Color32::from_rgba_unmultiplied(8, 10, 16, 170),
                );
            });

        // Escape key closes window when not editing a collection
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            if self.config_window.editing_collection_id.is_some() {
                self.config_window.editing_collection_id = None;
            } else if self.config_window.show_create_form {
                self.config_window.show_create_form = false;
            } else {
                self.config_window.open = false;
                return;
            }
        }

        let mut open = self.config_window.open;
        let mut collection_action = CollectionAction::None;
        let mut api_action = ApiConfigAction::None;

        egui::Window::new("Configuration")
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .default_size([760.0, 520.0])
            .min_size([640.0, 440.0])
            .frame(
                egui::Frame::window(&ctx.style())
                    .fill(BG_WINDOW)
                    .stroke(egui::Stroke::new(1.0_f32, BORDER_SUBTLE))
                    .corner_radius(10.0)
                    .inner_margin(egui::Margin::same(0)),
            )
            .show(ctx, |ui| {
                let total_height = ui.available_height().max(380.0);

                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);

                    // Left Navigation Rail
                    egui::Frame::NONE
                        .fill(BG_SIDEBAR)
                        .inner_margin(egui::Margin::symmetric(10, 14))
                        .show(ui, |ui| {
                            ui.set_width(176.0);
                            ui.set_min_height(total_height);

                            ui.label(
                                egui::RichText::new("SETTINGS")
                                    .small()
                                    .strong()
                                    .color(TEXT_MUTED),
                            );
                            ui.add_space(10.0);

                            for tab in ConfigTab::ALL {
                                let selected = self.config_window.active_tab == tab;
                                if render_sidebar_item(
                                    ui,
                                    tab,
                                    selected,
                                    if tab == ConfigTab::Collections {
                                        Some(self.collections.len())
                                    } else {
                                        None
                                    },
                                )
                                .clicked()
                                    && !selected
                                {
                                    self.config_window.active_tab = tab;
                                    self.config_window.feedback = None;
                                    self.config_window.confirm_delete_id = None;
                                }
                                ui.add_space(4.0);
                            }
                        });

                    // Vertical divider
                    let (div_rect, _) = ui.allocate_exact_size(
                        egui::vec2(1.0, total_height),
                        egui::Sense::hover(),
                    );
                    ui.painter().rect_filled(div_rect, 0.0_f32, BORDER_SUBTLE);

                    // Right Content Pane
                    egui::Frame::NONE
                        .inner_margin(egui::Margin::symmetric(20, 16))
                        .show(ui, |ui| {
                            ui.set_min_height(total_height - 32.0);
                            let active = self.config_window.active_tab;

                            // Section Header
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.label(
                                        egui::RichText::new(active.label())
                                            .strong()
                                            .size(18.0)
                                            .color(TEXT_PRIMARY),
                                    );
                                    ui.label(
                                        egui::RichText::new(active.subtitle())
                                            .small()
                                            .color(TEXT_MUTED),
                                    );
                                });

                                if active == ConfigTab::Collections {
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            let btn_label = if self.config_window.show_create_form {
                                                "Cancel"
                                            } else {
                                                "+ New Collection"
                                            };
                                            let resp = if self.config_window.show_create_form {
                                                ui.button(btn_label)
                                            } else {
                                                primary_button(ui, btn_label)
                                            };
                                            if resp.clicked() {
                                                self.config_window.show_create_form =
                                                    !self.config_window.show_create_form;
                                                self.config_window.feedback = None;
                                            }
                                        },
                                    );
                                }
                            });

                            ui.add_space(10.0);
                            ui.separator();
                            ui.add_space(10.0);

                            // Feedback banner
                            if let Some((is_ok, msg)) = &self.config_window.feedback {
                                render_feedback_banner(ui, *is_ok, msg);
                                ui.add_space(10.0);
                            }

                            // Scrollable Tab Body
                            let body_height = (ui.available_height() - 12.0).max(200.0);
                            egui::ScrollArea::vertical()
                                .id_salt(("config_tab_scroll", active as u8))
                                .max_height(body_height)
                                .auto_shrink([false, false])
                                .show(ui, |ui| match active {
                                    ConfigTab::Collections => {
                                        collection_action = render_collections_tab(
                                            ui,
                                            &self.collections,
                                            &mut self.config_window,
                                        );
                                    }
                                    ConfigTab::ApiConfig => {
                                        api_action =
                                            render_api_config_tab(ui, &mut self.config_window);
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
                                });
                        });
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
                        self.config_window.show_create_form = false;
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
                self.config_window.show_create_form = false;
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
                        self.config_window.saved_api_key = trimmed.to_string();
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

fn render_sidebar_item(
    ui: &mut egui::Ui,
    tab: ConfigTab,
    selected: bool,
    badge_count: Option<usize>,
) -> egui::Response {
    let height = 34.0_f32;
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::click());

    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let fill = if selected {
            egui::Color32::from_rgba_unmultiplied(99, 102, 241, 42)
        } else if response.hovered() {
            egui::Color32::from_rgb(28, 34, 48)
        } else {
            egui::Color32::TRANSPARENT
        };
        painter.rect_filled(rect, 6.0, fill);

        if selected {
            let pill = egui::Rect::from_min_size(
                egui::pos2(rect.left() + 2.0, rect.top() + 7.0),
                egui::vec2(3.0, rect.height() - 14.0),
            );
            painter.rect_filled(pill, 2.0, ACCENT);
        }

        let icon_rect = egui::Rect::from_center_size(
            egui::pos2(rect.left() + 20.0, rect.center().y),
            egui::vec2(14.0, 14.0),
        );
        let fg = if selected { TEXT_PRIMARY } else { TEXT_MUTED };
        draw_tab_icon(painter, icon_rect, tab, fg);

        let galley = painter.layout_no_wrap(
            tab.label().to_string(),
            egui::FontId::proportional(13.0),
            fg,
        );
        painter.galley(
            egui::pos2(icon_rect.right() + 9.0, rect.center().y - galley.size().y * 0.5),
            galley,
            fg,
        );

        if let Some(count) = badge_count {
            let badge_galley = painter.layout_no_wrap(
                count.to_string(),
                egui::FontId::proportional(11.0),
                if selected { TEXT_PRIMARY } else { TEXT_MUTED },
            );
            let badge_w = (badge_galley.size().x + 10.0).max(20.0);
            let badge_rect = egui::Rect::from_center_size(
                egui::pos2(rect.right() - badge_w * 0.5 - 8.0, rect.center().y),
                egui::vec2(badge_w, 18.0),
            );
            painter.rect_filled(
                badge_rect,
                9.0,
                egui::Color32::from_rgb(36, 43, 60),
            );
            painter.galley(
                egui::pos2(
                    badge_rect.center().x - badge_galley.size().x * 0.5,
                    badge_rect.center().y - badge_galley.size().y * 0.5,
                ),
                badge_galley,
                fg,
            );
        }
    }

    response
}

fn draw_tab_icon(
    painter: &egui::Painter,
    rect: egui::Rect,
    tab: ConfigTab,
    color: egui::Color32,
) {
    let stroke = egui::Stroke::new(1.4_f32, color);
    let p = |x: f32, y: f32| {
        egui::pos2(
            rect.left() + x * rect.width(),
            rect.top() + y * rect.height(),
        )
    };
    match tab {
        ConfigTab::Collections => {
            let top_left = egui::Rect::from_min_max(p(0.12, 0.12), p(0.45, 0.45));
            let top_right = egui::Rect::from_min_max(p(0.55, 0.12), p(0.88, 0.45));
            let bot_left = egui::Rect::from_min_max(p(0.12, 0.55), p(0.45, 0.88));
            let bot_right = egui::Rect::from_min_max(p(0.55, 0.55), p(0.88, 0.88));
            painter.rect_stroke(top_left, 1.5, stroke, egui::StrokeKind::Inside);
            painter.rect_stroke(top_right, 1.5, stroke, egui::StrokeKind::Inside);
            painter.rect_stroke(bot_left, 1.5, stroke, egui::StrokeKind::Inside);
            painter.rect_stroke(bot_right, 1.5, stroke, egui::StrokeKind::Inside);
        }
        ConfigTab::ApiConfig => {
            painter.circle_stroke(p(0.32, 0.5), rect.width() * 0.2, stroke);
            painter.line_segment([p(0.52, 0.5), p(0.9, 0.5)], stroke);
            painter.line_segment([p(0.75, 0.5), p(0.75, 0.7)], stroke);
            painter.line_segment([p(0.88, 0.5), p(0.88, 0.68)], stroke);
        }
        ConfigTab::LibrarySummary => {
            painter.line_segment([p(0.14, 0.85), p(0.88, 0.85)], stroke);
            painter.rect_filled(
                egui::Rect::from_min_max(p(0.18, 0.52), p(0.34, 0.85)),
                1.0,
                color,
            );
            painter.rect_filled(
                egui::Rect::from_min_max(p(0.42, 0.25), p(0.58, 0.85)),
                1.0,
                color,
            );
            painter.rect_filled(
                egui::Rect::from_min_max(p(0.66, 0.38), p(0.82, 0.85)),
                1.0,
                color,
            );
        }
    }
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
        .inner_margin(egui::Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(egui::RichText::new(msg).small().color(text));
        });
}

fn render_collections_tab(
    ui: &mut egui::Ui,
    collections: &[Collection],
    state: &mut ConfigWindowState,
) -> CollectionAction {
    let mut action = CollectionAction::None;

    if state.show_create_form {
        egui::Frame::NONE
            .fill(BG_CARD)
            .stroke(egui::Stroke::new(1.0_f32, ACCENT))
            .corner_radius(8.0)
            .inner_margin(egui::Margin::same(14))
            .show(ui, |ui| {
                ui.label(
                    egui::RichText::new("New Collection")
                        .strong()
                        .color(TEXT_PRIMARY),
                );
                ui.add_space(8.0);

                ui.label(egui::RichText::new("Name").small().color(TEXT_MUTED));
                let name_resp = ui.add(
                    egui::TextEdit::singleline(&mut state.new_collection_name)
                        .hint_text("e.g. Sci-Fi Favorites, Oscar Winners...")
                        .desired_width(f32::INFINITY),
                );
                ui.add_space(8.0);

                ui.label(
                    egui::RichText::new("Description (optional)")
                        .small()
                        .color(TEXT_MUTED),
                );
                let desc_resp = ui.add(
                    egui::TextEdit::singleline(&mut state.new_collection_desc)
                        .hint_text("Short note about this collection")
                        .desired_width(f32::INFINITY),
                );
                ui.add_space(10.0);

                let enter_pressed = (name_resp.lost_focus() || desc_resp.lost_focus())
                    && ui.input(|i| i.key_pressed(egui::Key::Enter));

                ui.horizontal(|ui| {
                    let can_create = !state.new_collection_name.trim().is_empty();
                    if ui
                        .add_enabled(
                            can_create,
                            egui::Button::new(
                                egui::RichText::new("Create Collection")
                                    .color(egui::Color32::WHITE),
                            )
                            .fill(ACCENT),
                        )
                        .clicked()
                        || (enter_pressed && can_create)
                    {
                        action = CollectionAction::Create {
                            name: state.new_collection_name.clone(),
                            desc: state.new_collection_desc.clone(),
                        };
                    }
                    if ui.button("Cancel").clicked() {
                        state.show_create_form = false;
                    }
                });
            });
        ui.add_space(12.0);
    }

    if collections.is_empty() {
        egui::Frame::NONE
            .fill(BG_CARD)
            .stroke(egui::Stroke::new(1.0_f32, BORDER_SUBTLE))
            .corner_radius(8.0)
            .inner_margin(egui::Margin::same(24))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.vertical_centered(|ui| {
                    ui.label(
                        egui::RichText::new("No collections yet")
                            .strong()
                            .size(15.0)
                            .color(TEXT_PRIMARY),
                    );
                    ui.add_space(4.0);
                    ui.label(
                        egui::RichText::new(
                            "Group movies by genre, franchise, or mood. Click \"+ New Collection\" to create your first one.",
                        )
                        .small()
                        .color(TEXT_MUTED),
                    );
                    if !state.show_create_form {
                        ui.add_space(12.0);
                        if primary_button(ui, "+ Create First Collection").clicked() {
                            state.show_create_form = true;
                        }
                    }
                });
            });
        return action;
    }

    for col in collections {
        let is_editing = state.editing_collection_id == Some(col.id);
        let is_confirming_delete = state.confirm_delete_id == Some(col.id);

        egui::Frame::NONE
            .fill(BG_CARD)
            .stroke(egui::Stroke::new(
                1.0_f32,
                if is_editing { ACCENT } else { BORDER_SUBTLE },
            ))
            .corner_radius(8.0)
            .inner_margin(egui::Margin::same(12))
            .show(ui, |ui| {
                if is_editing {
                    ui.label(egui::RichText::new("Collection Name").small().color(TEXT_MUTED));
                    let name_resp = ui.add(
                        egui::TextEdit::singleline(&mut state.edit_collection_name)
                            .desired_width(f32::INFINITY),
                    );
                    ui.add_space(6.0);
                    ui.label(egui::RichText::new("Description").small().color(TEXT_MUTED));
                    let desc_resp = ui.add(
                        egui::TextEdit::singleline(&mut state.edit_collection_desc)
                            .hint_text("Optional description")
                            .desired_width(f32::INFINITY),
                    );
                    ui.add_space(10.0);

                    let enter_pressed = (name_resp.lost_focus() || desc_resp.lost_focus())
                        && ui.input(|i| i.key_pressed(egui::Key::Enter));

                    ui.horizontal(|ui| {
                        let can_save = !state.edit_collection_name.trim().is_empty();
                        if ui
                            .add_enabled(
                                can_save,
                                egui::Button::new(
                                    egui::RichText::new("Save Changes").color(egui::Color32::WHITE),
                                )
                                .fill(ACCENT),
                            )
                            .clicked()
                            || (enter_pressed && can_save)
                        {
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
                                ui.label(
                                    egui::RichText::new(&col.name)
                                        .strong()
                                        .size(14.0)
                                        .color(TEXT_PRIMARY),
                                );
                                let count_label = if col.movie_count == 1 {
                                    "1 movie".to_string()
                                } else {
                                    format!("{} movies", col.movie_count)
                                };
                                egui::Frame::NONE
                                    .fill(egui::Color32::from_rgb(35, 42, 58))
                                    .corner_radius(10.0)
                                    .inner_margin(egui::Margin::symmetric(8, 2))
                                    .show(ui, |ui| {
                                        ui.label(
                                            egui::RichText::new(count_label)
                                                .small()
                                                .color(TEXT_MUTED),
                                        );
                                    });
                            });
                            if !col.description.is_empty() {
                                ui.add_space(2.0);
                                ui.label(
                                    egui::RichText::new(&col.description)
                                        .small()
                                        .color(TEXT_MUTED),
                                );
                            }
                        });

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if is_confirming_delete {
                                if ui.button("Cancel").clicked() {
                                    action = CollectionAction::CancelDelete;
                                }
                                if ui
                                    .add(
                                        egui::Button::new(
                                            egui::RichText::new("Confirm Delete")
                                                .color(egui::Color32::WHITE),
                                        )
                                        .fill(egui::Color32::from_rgb(185, 28, 28)),
                                    )
                                    .clicked()
                                {
                                    action = CollectionAction::ConfirmDelete(col.id);
                                }
                            } else {
                                if ui
                                    .button(egui::RichText::new("Delete").color(COLOR_RED))
                                    .clicked()
                                {
                                    action = CollectionAction::RequestDelete(col.id);
                                }
                                if ui.button("Edit").clicked() {
                                    action = CollectionAction::StartEdit(col.clone());
                                }
                            }
                        });
                    });
                }
            });
        ui.add_space(8.0);
    }

    action
}

fn render_api_config_tab(ui: &mut egui::Ui, state: &mut ConfigWindowState) -> ApiConfigAction {
    let mut action = ApiConfigAction::None;
    let is_configured = !state.saved_api_key.is_empty();
    let is_dirty = state.tmdb_api_key_input.trim() != state.saved_api_key;

    egui::Frame::NONE
        .fill(BG_CARD)
        .stroke(egui::Stroke::new(1.0_f32, BORDER_SUBTLE))
        .corner_radius(8.0)
        .inner_margin(egui::Margin::same(16))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("The Movie Database (TMDB)")
                        .strong()
                        .size(15.0)
                        .color(TEXT_PRIMARY),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let (badge_text, badge_color, badge_bg) = if is_configured {
                        (
                            "● Configured",
                            COLOR_GREEN,
                            egui::Color32::from_rgba_unmultiplied(16, 185, 129, 28),
                        )
                    } else {
                        (
                            "○ Not Configured",
                            TEXT_MUTED,
                            egui::Color32::from_rgb(35, 42, 58),
                        )
                    };
                    egui::Frame::NONE
                        .fill(badge_bg)
                        .corner_radius(10.0)
                        .inner_margin(egui::Margin::symmetric(10, 3))
                        .show(ui, |ui| {
                            ui.label(egui::RichText::new(badge_text).small().color(badge_color));
                        });
                });
            });

            ui.add_space(6.0);
            ui.label(
                egui::RichText::new(
                    "Your TMDB API key is stored locally in the SQLite database and used for authenticated TMDB requests.",
                )
                .small()
                .color(TEXT_MUTED),
            );

            ui.add_space(14.0);
            ui.label(egui::RichText::new("API Key").small().color(TEXT_MUTED));
            ui.add_space(4.0);

            let mut enter_pressed = false;
            ui.horizontal(|ui| {
                let input_w = (ui.available_width() - 68.0).max(180.0);
                let resp = ui.add(
                    egui::TextEdit::singleline(&mut state.tmdb_api_key_input)
                        .password(!state.show_api_key)
                        .hint_text("Paste your TMDB API key (v3 auth or Read Access Token)...")
                        .desired_width(input_w),
                );
                enter_pressed =
                    resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));

                let toggle_label = if state.show_api_key { "Hide" } else { "Show" };
                if ui
                    .add_sized([60.0, 24.0], egui::Button::new(toggle_label))
                    .clicked()
                {
                    state.show_api_key = !state.show_api_key;
                }
            });

            ui.add_space(14.0);
            ui.horizontal(|ui| {
                let can_save = !state.tmdb_api_key_input.trim().is_empty() && is_dirty;
                if ui
                    .add_enabled(
                        can_save,
                        egui::Button::new(
                            egui::RichText::new("Save API Key").color(egui::Color32::WHITE),
                        )
                        .fill(ACCENT),
                    )
                    .clicked()
                    || (enter_pressed && can_save)
                {
                    action = ApiConfigAction::SaveKey(state.tmdb_api_key_input.clone());
                }

                if is_configured
                    && ui
                        .button(egui::RichText::new("Clear Key").color(COLOR_RED))
                        .clicked()
                {
                    action = ApiConfigAction::ClearKey;
                }

                if is_dirty && !state.tmdb_api_key_input.trim().is_empty() {
                    ui.label(
                        egui::RichText::new("Unsaved changes")
                            .small()
                            .color(COLOR_AMBER),
                    );
                }
            });
        });

    ui.add_space(10.0);
    egui::Frame::NONE
        .fill(BG_INPUT)
        .stroke(egui::Stroke::new(1.0_f32, BORDER_SUBTLE))
        .corner_radius(8.0)
        .inner_margin(egui::Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                egui::RichText::new("Where to find your key")
                    .small()
                    .strong()
                    .color(TEXT_PRIMARY),
            );
            ui.add_space(2.0);
            ui.label(
                egui::RichText::new(
                    "Sign in at themoviedb.org → Account Settings → API to view or generate your API key.",
                )
                .small()
                .color(TEXT_MUTED),
            );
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

    let watched_ratio = if total_movies == 0 {
        0.0_f32
    } else {
        watched_count as f32 / total_movies as f32
    };
    let tmdb_ratio = if total_movies == 0 {
        0.0_f32
    } else {
        tmdb_matched_count as f32 / total_movies as f32
    };

    // Row 1: Primary KPI Cards
    ui.columns(4, |cols| {
        summary_stat_card(
            &mut cols[0],
            "Total Movies",
            &total_movies.to_string(),
            &format_file_size(total_size),
            ACCENT,
        );
        summary_stat_card(
            &mut cols[1],
            "Watched",
            &watched_count.to_string(),
            &format!("{unwatched_count} unwatched"),
            COLOR_GREEN,
        );
        summary_stat_card(
            &mut cols[2],
            "Collections",
            &collections.len().to_string(),
            &format!("{} folder(s)", directories.len()),
            egui::Color32::from_rgb(56, 189, 248),
        );
        summary_stat_card(
            &mut cols[3],
            "Health",
            &missing_count.to_string(),
            &format!("{duplicate_group_count} duplicate grp"),
            if missing_count > 0 {
                COLOR_RED
            } else {
                COLOR_AMBER
            },
        );
    });

    ui.add_space(10.0);

    // Row 2: Progress Bars (Watched & TMDB Coverage)
    ui.columns(2, |cols| {
        progress_card(
            &mut cols[0],
            "Watch Progress",
            &format!("{:.0}% ({watched_count}/{total_movies})", watched_ratio * 100.0_f32),
            watched_ratio,
            COLOR_GREEN,
        );
        progress_card(
            &mut cols[1],
            "TMDB Metadata Coverage",
            &format!(
                "{:.0}% ({tmdb_matched_count}/{total_movies})",
                tmdb_ratio * 100.0_f32
            ),
            tmdb_ratio,
            ACCENT,
        );
    });

    ui.add_space(10.0);

    // Row 3: Format Distribution Bar
    egui::Frame::NONE
        .fill(BG_CARD)
        .stroke(egui::Stroke::new(1.0_f32, BORDER_SUBTLE))
        .corner_radius(8.0)
        .inner_margin(egui::Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                egui::RichText::new("Format Distribution")
                    .strong()
                    .color(TEXT_PRIMARY),
            );
            ui.add_space(8.0);

            let bar_width = ui.available_width();
            let (bar_rect, _) =
                ui.allocate_exact_size(egui::vec2(bar_width, 8.0), egui::Sense::hover());
            let painter = ui.painter();
            painter.rect_filled(bar_rect, 4.0, BG_INPUT);

            if total_movies > 0 {
                let mp4_color = egui::Color32::from_rgb(99, 102, 241);
                let avi_color = egui::Color32::from_rgb(245, 158, 11);
                let mkv_color = egui::Color32::from_rgb(16, 185, 129);

                let total_f = total_movies as f32;
                let mut x = bar_rect.left();
                for (count, color) in [
                    (mp4_count, mp4_color),
                    (avi_count, avi_color),
                    (mkv_count, mkv_color),
                ] {
                    if count > 0 {
                        let seg_w = (count as f32 / total_f) * bar_rect.width();
                        let seg_rect = egui::Rect::from_min_size(
                            egui::pos2(x, bar_rect.top()),
                            egui::vec2(seg_w.max(3.0), bar_rect.height()),
                        );
                        painter.rect_filled(seg_rect, 2.0, color);
                        x += seg_w;
                    }
                }
            }

            ui.add_space(8.0);
            ui.columns(3, |cols| {
                format_legend_item(
                    &mut cols[0],
                    "MP4",
                    mp4_count,
                    mp4_size,
                    egui::Color32::from_rgb(99, 102, 241),
                );
                format_legend_item(
                    &mut cols[1],
                    "AVI",
                    avi_count,
                    avi_size,
                    egui::Color32::from_rgb(245, 158, 11),
                );
                format_legend_item(
                    &mut cols[2],
                    "MKV",
                    mkv_count,
                    mkv_size,
                    egui::Color32::from_rgb(16, 185, 129),
                );
            });
        });

    ui.add_space(10.0);

    // Row 4: Database Path with Copy button
    egui::Frame::NONE
        .fill(BG_CARD)
        .stroke(egui::Stroke::new(1.0_f32, BORDER_SUBTLE))
        .corner_radius(8.0)
        .inner_margin(egui::Margin::same(12))
        .show(ui, |ui| {
            let db_str = db_path.to_string_lossy();
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(
                        egui::RichText::new("SQLite Database Location")
                            .strong()
                            .color(TEXT_PRIMARY),
                    );
                    ui.label(egui::RichText::new(db_str.as_ref()).small().color(TEXT_MUTED));
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Copy Path").clicked() {
                        ui.ctx().copy_text(db_str.into_owned());
                    }
                });
            });
        });
}

fn summary_stat_card(
    ui: &mut egui::Ui,
    title: &str,
    value: &str,
    subtitle: &str,
    accent: egui::Color32,
) {
    egui::Frame::NONE
        .fill(BG_CARD)
        .stroke(egui::Stroke::new(1.0_f32, BORDER_SUBTLE))
        .corner_radius(8.0)
        .inner_margin(egui::Margin::same(10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (dot_rect, _) =
                    ui.allocate_exact_size(egui::vec2(6.0, 6.0), egui::Sense::hover());
                ui.painter().circle_filled(dot_rect.center(), 3.0, accent);
                ui.label(egui::RichText::new(title).small().color(TEXT_MUTED));
            });
            ui.add_space(2.0);
            ui.label(
                egui::RichText::new(value)
                    .strong()
                    .size(20.0)
                    .color(TEXT_PRIMARY),
            );
            ui.label(egui::RichText::new(subtitle).small().color(TEXT_MUTED));
        });
}

fn progress_card(
    ui: &mut egui::Ui,
    title: &str,
    value_label: &str,
    ratio: f32,
    fill_color: egui::Color32,
) {
    egui::Frame::NONE
        .fill(BG_CARD)
        .stroke(egui::Stroke::new(1.0_f32, BORDER_SUBTLE))
        .corner_radius(8.0)
        .inner_margin(egui::Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(title).strong().color(TEXT_PRIMARY));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(egui::RichText::new(value_label).small().color(TEXT_MUTED));
                });
            });
            ui.add_space(6.0);
            let (bar_rect, _) = ui.allocate_exact_size(
                egui::vec2(ui.available_width(), 6.0),
                egui::Sense::hover(),
            );
            ui.painter().rect_filled(bar_rect, 3.0, BG_INPUT);
            if ratio > 0.0_f32 {
                let filled = egui::Rect::from_min_size(
                    bar_rect.min,
                    egui::vec2((bar_rect.width() * ratio.clamp(0.0, 1.0)).max(4.0), 6.0),
                );
                ui.painter().rect_filled(filled, 3.0, fill_color);
            }
        });
}

fn format_legend_item(
    ui: &mut egui::Ui,
    label: &str,
    count: usize,
    size: i64,
    color: egui::Color32,
) {
    ui.horizontal(|ui| {
        let (dot_rect, _) =
            ui.allocate_exact_size(egui::vec2(8.0, 8.0), egui::Sense::hover());
        ui.painter().circle_filled(dot_rect.center(), 4.0, color);
        ui.vertical(|ui| {
            ui.label(egui::RichText::new(label).strong().color(TEXT_PRIMARY));
            ui.label(
                egui::RichText::new(format!("{count} file(s) • {}", format_file_size(size)))
                    .small()
                    .color(TEXT_MUTED),
            );
        });
    });
}
