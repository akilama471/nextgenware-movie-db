use eframe::egui;

use crate::models::{SortDirection, SortField};
use super::config_window::ConfigTab;
use super::{ExtensionFilter, MovieDbApp};

const FLUENT_BG: egui::Color32 = egui::Color32::from_rgb(24, 29, 41);
const FLUENT_SURFACE: egui::Color32 = egui::Color32::from_rgb(32, 39, 54);
const FLUENT_SURFACE_HOVER: egui::Color32 = egui::Color32::from_rgb(43, 52, 71);
const FLUENT_SURFACE_PRESS: egui::Color32 = egui::Color32::from_rgb(26, 32, 45);
const FLUENT_BORDER: egui::Color32 = egui::Color32::from_rgb(52, 61, 82);
const FLUENT_ACCENT: egui::Color32 = egui::Color32::from_rgb(99, 102, 241);
const FLUENT_ACCENT_HOVER: egui::Color32 = egui::Color32::from_rgb(114, 117, 245);
const FLUENT_ACCENT_PRESS: egui::Color32 = egui::Color32::from_rgb(79, 70, 229);
const FLUENT_TEXT: egui::Color32 = egui::Color32::from_rgb(241, 245, 249);
const FLUENT_TEXT_MUTED: egui::Color32 = egui::Color32::from_rgb(156, 163, 175);

#[derive(Debug, Clone, Copy)]
enum FluentIcon {
    Film,
    FolderPlus,
    FilePlus,
    Folder,
    Refresh,
    CloudSync,
    ShieldCheck,
    SortAsc,
    SortDesc,
    Eye,
    Copy,
    AlertTriangle,
    Search,
    Settings,
}

impl MovieDbApp {
    pub(super) fn render_top_bar(&mut self, ctx: &egui::Context) {
        let mut filter_changed = false;

        egui::TopBottomPanel::top("top_action_bar")
            .frame(
                egui::Frame::NONE
                    .fill(FLUENT_BG)
                    .inner_margin(egui::Margin::symmetric(16, 10))
                    .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(38, 45, 61))),
            )
            .show(ctx, |ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);

                    // Row 1: Fluent Command Bar (Brand + Actions + Search)
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(8.0, 6.0);

                        // Brand chip
                        egui::Frame::NONE
                            .fill(egui::Color32::from_rgba_unmultiplied(99, 102, 241, 32))
                            .stroke(egui::Stroke::new(
                                1.0_f32,
                                egui::Color32::from_rgba_unmultiplied(99, 102, 241, 95),
                            ))
                            .corner_radius(6.0)
                            .inner_margin(egui::Margin::symmetric(10, 6))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 6.0;
                                    let (icon_rect, _) = ui.allocate_exact_size(
                                        egui::vec2(14.0, 14.0),
                                        egui::Sense::hover(),
                                    );
                                    draw_icon(
                                        ui.painter(),
                                        icon_rect,
                                        FluentIcon::Film,
                                        egui::Color32::from_rgb(165, 180, 252),
                                    );
                                    ui.label(
                                        egui::RichText::new("MovieDB")
                                            .strong()
                                            .size(13.5)
                                            .color(egui::Color32::from_rgb(199, 210, 254)),
                                    );
                                });
                            });

                        if fluent_button(ui, FluentIcon::FolderPlus, "Add Folder", true, true)
                            .on_hover_text("Add a movie folder to scan automatically")
                            .clicked()
                        {
                            self.add_folder_via_dialog(ctx);
                        }

                        if fluent_button(ui, FluentIcon::FilePlus, "Add Movie", false, true)
                            .on_hover_text("Select an individual movie file to add")
                            .clicked()
                        {
                            self.pick_movie_file_for_add(ctx);
                        }

                        if fluent_button(
                            ui,
                            FluentIcon::Folder,
                            &format!("Folders ({})", self.directories.len()),
                            false,
                            true,
                        )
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
                        if fluent_button(
                            ui,
                            FluentIcon::Refresh,
                            rescan_label,
                            false,
                            !self.is_scanning,
                        )
                        .on_hover_text("Rescan all watched folders for *.mp4, *.avi, *.mkv")
                        .clicked()
                        {
                            self.trigger_background_scan(ctx.clone(), "Scanning watched folders...");
                        }

                        let tmdb_label = if self.is_syncing_tmdb {
                            "Syncing..."
                        } else {
                            "Sync TMDB"
                        };
                        if fluent_button(
                            ui,
                            FluentIcon::CloudSync,
                            tmdb_label,
                            false,
                            !self.is_syncing_tmdb,
                        )
                        .on_hover_text("Fetch TMDB details & posters for movies with a TMDB ID")
                        .clicked()
                        {
                            self.trigger_tmdb_sync(ctx.clone());
                        }

                        let check_label = if self.is_validating_files {
                            "Checking..."
                        } else {
                            "Check Files"
                        };
                        if fluent_button(
                            ui,
                            FluentIcon::ShieldCheck,
                            check_label,
                            false,
                            !self.is_validating_files,
                        )
                        .on_hover_text(
                            "Validate in background that all movie files still exist on disk",
                        )
                        .clicked()
                        {
                            self.trigger_file_validation(ctx.clone());
                        }

                        if fluent_button(ui, FluentIcon::Settings, "Config", false, true)
                            .on_hover_text(
                                "Open Configuration (Collections, TMDB API Key, Library Summary)",
                            )
                            .clicked()
                        {
                            self.open_config_window(ConfigTab::Collections);
                        }

                        // Right-aligned Fluent Search Box
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            render_fluent_search_box(ui, &mut self.search, &mut filter_changed);
                        });
                    });

                    // Row 2: Fluent Segmented Filter & Sort Strip
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(8.0, 6.0);

                        // Sort segmented group
                        fluent_pill_group(ui, |ui| {
                            let is_name_sort = self.sort_by == SortField::Name;
                            let name_icon = if is_name_sort && self.sort_dir == SortDirection::Desc
                            {
                                FluentIcon::SortDesc
                            } else {
                                FluentIcon::SortAsc
                            };
                            if fluent_pill_toggle(
                                ui,
                                Some(name_icon),
                                "Name",
                                is_name_sort,
                                None,
                            )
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
                            let date_icon = if is_date_sort && self.sort_dir == SortDirection::Asc
                            {
                                FluentIcon::SortAsc
                            } else {
                                FluentIcon::SortDesc
                            };
                            if fluent_pill_toggle(
                                ui,
                                Some(date_icon),
                                "Date",
                                is_date_sort,
                                None,
                            )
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
                        });

                        // Format segmented group
                        fluent_pill_group(ui, |ui| {
                            for ext in ExtensionFilter::ALL {
                                if fluent_pill_toggle(
                                    ui,
                                    None,
                                    ext.label(),
                                    self.extension_filter == ext,
                                    None,
                                )
                                .clicked()
                                {
                                    self.extension_filter = ext;
                                    filter_changed = true;
                                }
                            }
                        });

                        // Watched filter pill
                        if fluent_pill_toggle(
                            ui,
                            Some(FluentIcon::Eye),
                            "Watched",
                            self.watched_only,
                            Some(egui::Color32::from_rgb(16, 185, 129)),
                        )
                        .on_hover_text("Show watched movies only")
                        .clicked()
                        {
                            self.watched_only = !self.watched_only;
                            filter_changed = true;
                        }

                        // Duplicates filter pill
                        if !self.duplicate_groups.is_empty() || self.show_duplicates_only {
                            let dup_label =
                                format!("Duplicates ({})", self.duplicate_groups.len());
                            if fluent_pill_toggle(
                                ui,
                                Some(FluentIcon::Copy),
                                &dup_label,
                                self.show_duplicates_only,
                                Some(egui::Color32::from_rgb(245, 158, 11)),
                            )
                            .on_hover_text("Group and inspect duplicate movies in your library")
                            .clicked()
                            {
                                self.show_duplicates_only = !self.show_duplicates_only;
                                if self.show_duplicates_only {
                                    self.show_missing_only = false;
                                }
                                filter_changed = true;
                            }
                        }

                        // Missing files filter pill
                        if self.missing_count > 0 || self.show_missing_only {
                            let missing_label = format!("Missing ({})", self.missing_count);
                            if fluent_pill_toggle(
                                ui,
                                Some(FluentIcon::AlertTriangle),
                                &missing_label,
                                self.show_missing_only,
                                Some(egui::Color32::from_rgb(239, 68, 68)),
                            )
                            .on_hover_text("Show movies whose files were not found on disk")
                            .clicked()
                            {
                                self.show_missing_only = !self.show_missing_only;
                                if self.show_missing_only {
                                    self.show_duplicates_only = false;
                                }
                                filter_changed = true;
                            }
                        }
                    });
                });
            });

        if filter_changed {
            self.reload_movies();
        }
    }
}

fn fluent_button(
    ui: &mut egui::Ui,
    icon: FluentIcon,
    label: &str,
    primary: bool,
    enabled: bool,
) -> egui::Response {
    let font_id = egui::FontId::proportional(13.0);
    let galley = ui.painter().layout_no_wrap(
        label.to_string(),
        font_id,
        if enabled {
            FLUENT_TEXT
        } else {
            FLUENT_TEXT_MUTED
        },
    );

    let icon_size = 14.0_f32;
    let gap = 6.0_f32;
    let pad_x = 11.0_f32;
    let height = 30.0_f32;
    let width = pad_x * 2.0 + icon_size + gap + galley.size().x;

    let sense = if enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, height), sense);

    if ui.is_rect_visible(rect) {
        let (fill, border_color, fg_color) = if !enabled {
            (
                egui::Color32::from_rgb(28, 33, 46),
                egui::Color32::from_rgb(42, 48, 64),
                egui::Color32::from_rgb(107, 114, 128),
            )
        } else if primary {
            let bg = if response.is_pointer_button_down_on() {
                FLUENT_ACCENT_PRESS
            } else if response.hovered() {
                FLUENT_ACCENT_HOVER
            } else {
                FLUENT_ACCENT
            };
            (
                bg,
                egui::Color32::from_rgba_unmultiplied(255, 255, 255, 45),
                egui::Color32::WHITE,
            )
        } else {
            let bg = if response.is_pointer_button_down_on() {
                FLUENT_SURFACE_PRESS
            } else if response.hovered() {
                FLUENT_SURFACE_HOVER
            } else {
                FLUENT_SURFACE
            };
            (bg, FLUENT_BORDER, FLUENT_TEXT)
        };

        let painter = ui.painter();
        painter.rect_filled(rect, 6.0, fill);
        painter.rect_stroke(
            rect,
            6.0,
            egui::Stroke::new(1.0_f32, border_color),
            egui::StrokeKind::Inside,
        );

        let icon_rect = egui::Rect::from_center_size(
            egui::pos2(rect.left() + pad_x + icon_size * 0.5, rect.center().y),
            egui::vec2(icon_size, icon_size),
        );
        draw_icon(painter, icon_rect, icon, fg_color);

        let text_pos = egui::pos2(
            icon_rect.right() + gap,
            rect.center().y - galley.size().y * 0.5,
        );
        painter.galley(text_pos, galley, fg_color);
    }

    response
}

fn fluent_pill_group(ui: &mut egui::Ui, add_contents: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::NONE
        .fill(egui::Color32::from_rgb(17, 21, 31))
        .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(42, 49, 68)))
        .corner_radius(7.0)
        .inner_margin(egui::Margin::same(3))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                add_contents(ui);
            });
        });
}

fn fluent_pill_toggle(
    ui: &mut egui::Ui,
    icon: Option<FluentIcon>,
    label: &str,
    selected: bool,
    accent: Option<egui::Color32>,
) -> egui::Response {
    let font_id = egui::FontId::proportional(12.0);
    let galley = ui.painter().layout_no_wrap(label.to_string(), font_id, FLUENT_TEXT);

    let icon_size = 12.0_f32;
    let gap = 5.0_f32;
    let pad_x = 9.0_f32;
    let height = 24.0_f32;
    let icon_w = if icon.is_some() { icon_size + gap } else { 0.0 };
    let width = pad_x * 2.0 + icon_w + galley.size().x;

    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let base_accent = accent.unwrap_or(FLUENT_ACCENT);
        let (fill, stroke, fg) = if selected {
            (
                egui::Color32::from_rgba_unmultiplied(
                    base_accent.r(),
                    base_accent.g(),
                    base_accent.b(),
                    55,
                ),
                egui::Stroke::new(
                    1.0_f32,
                    egui::Color32::from_rgba_unmultiplied(
                        base_accent.r(),
                        base_accent.g(),
                        base_accent.b(),
                        160,
                    ),
                ),
                egui::Color32::WHITE,
            )
        } else if response.hovered() {
            (
                FLUENT_SURFACE_HOVER,
                egui::Stroke::new(1.0_f32, FLUENT_BORDER),
                FLUENT_TEXT,
            )
        } else {
            (
                egui::Color32::TRANSPARENT,
                egui::Stroke::NONE,
                FLUENT_TEXT_MUTED,
            )
        };

        let painter = ui.painter();
        painter.rect_filled(rect, 5.0, fill);
        if stroke != egui::Stroke::NONE {
            painter.rect_stroke(rect, 5.0, stroke, egui::StrokeKind::Inside);
        }

        let mut text_x = rect.left() + pad_x;
        if let Some(ic) = icon {
            let icon_rect = egui::Rect::from_center_size(
                egui::pos2(text_x + icon_size * 0.5, rect.center().y),
                egui::vec2(icon_size, icon_size),
            );
            let icon_color = if selected || accent.is_some() {
                if selected { fg } else { base_accent }
            } else {
                fg
            };
            draw_icon(painter, icon_rect, ic, icon_color);
            text_x = icon_rect.right() + gap;
        }

        let text_pos = egui::pos2(text_x, rect.center().y - galley.size().y * 0.5);
        painter.galley(text_pos, galley, fg);
    }

    response
}

fn render_fluent_search_box(
    ui: &mut egui::Ui,
    search: &mut String,
    filter_changed: &mut bool,
) {
    let box_id = ui.make_persistent_id("fluent_search_box");
    let has_focus = ui.memory(|m| m.has_focus(box_id));
    let border_color = if has_focus {
        FLUENT_ACCENT
    } else {
        FLUENT_BORDER
    };

    egui::Frame::NONE
        .fill(egui::Color32::from_rgb(16, 20, 30))
        .stroke(egui::Stroke::new(1.0_f32, border_color))
        .corner_radius(6.0)
        .inner_margin(egui::Margin::symmetric(8, 4))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let (icon_rect, _) =
                    ui.allocate_exact_size(egui::vec2(13.0, 13.0), egui::Sense::hover());
                draw_icon(
                    ui.painter(),
                    icon_rect,
                    FluentIcon::Search,
                    if has_focus {
                        FLUENT_ACCENT
                    } else {
                        FLUENT_TEXT_MUTED
                    },
                );

                let resp = ui.add(
                    egui::TextEdit::singleline(search)
                        .id(box_id)
                        .frame(false)
                        .desired_width(185.0)
                        .hint_text("Search movies..."),
                );
                if resp.changed() {
                    *filter_changed = true;
                }

                if !search.is_empty() && ui.small_button("✕").clicked() {
                    search.clear();
                    *filter_changed = true;
                }
            });
        });
}

fn draw_icon(
    painter: &egui::Painter,
    rect: egui::Rect,
    icon: FluentIcon,
    color: egui::Color32,
) {
    let stroke = egui::Stroke::new(1.4_f32, color);
    let p = |x: f32, y: f32| egui::pos2(rect.left() + x * rect.width(), rect.top() + y * rect.height());

    match icon {
        FluentIcon::Film => {
            let outer = egui::Rect::from_min_max(p(0.1, 0.16), p(0.9, 0.84));
            painter.rect_stroke(outer, 2.0, stroke, egui::StrokeKind::Inside);
            painter.line_segment([p(0.32, 0.16), p(0.32, 0.84)], stroke);
            painter.line_segment([p(0.68, 0.16), p(0.68, 0.84)], stroke);
            painter.line_segment([p(0.1, 0.5), p(0.32, 0.5)], stroke);
            painter.line_segment([p(0.68, 0.5), p(0.9, 0.5)], stroke);
        }
        FluentIcon::FolderPlus => {
            painter.line_segment([p(0.1, 0.22), p(0.4, 0.22)], stroke);
            painter.line_segment([p(0.4, 0.22), p(0.5, 0.34)], stroke);
            painter.line_segment([p(0.5, 0.34), p(0.9, 0.34)], stroke);
            painter.line_segment([p(0.9, 0.34), p(0.9, 0.82)], stroke);
            painter.line_segment([p(0.9, 0.82), p(0.1, 0.82)], stroke);
            painter.line_segment([p(0.1, 0.82), p(0.1, 0.22)], stroke);
            painter.line_segment([p(0.5, 0.46), p(0.5, 0.7)], stroke);
            painter.line_segment([p(0.38, 0.58), p(0.62, 0.58)], stroke);
        }
        FluentIcon::FilePlus => {
            painter.line_segment([p(0.2, 0.12), p(0.62, 0.12)], stroke);
            painter.line_segment([p(0.62, 0.12), p(0.82, 0.32)], stroke);
            painter.line_segment([p(0.82, 0.32), p(0.82, 0.88)], stroke);
            painter.line_segment([p(0.82, 0.88), p(0.2, 0.88)], stroke);
            painter.line_segment([p(0.2, 0.88), p(0.2, 0.12)], stroke);
            painter.line_segment([p(0.51, 0.45), p(0.51, 0.73)], stroke);
            painter.line_segment([p(0.37, 0.59), p(0.65, 0.59)], stroke);
        }
        FluentIcon::Folder => {
            painter.line_segment([p(0.1, 0.22), p(0.4, 0.22)], stroke);
            painter.line_segment([p(0.4, 0.22), p(0.5, 0.34)], stroke);
            painter.line_segment([p(0.5, 0.34), p(0.9, 0.34)], stroke);
            painter.line_segment([p(0.9, 0.34), p(0.9, 0.82)], stroke);
            painter.line_segment([p(0.9, 0.82), p(0.1, 0.82)], stroke);
            painter.line_segment([p(0.1, 0.82), p(0.1, 0.22)], stroke);
        }
        FluentIcon::Refresh => {
            painter.circle_stroke(rect.center(), rect.width() * 0.34, stroke);
            painter.line_segment([p(0.68, 0.16), p(0.86, 0.22)], stroke);
            painter.line_segment([p(0.86, 0.22), p(0.76, 0.38)], stroke);
        }
        FluentIcon::CloudSync => {
            let box_r = egui::Rect::from_min_max(p(0.14, 0.24), p(0.86, 0.76));
            painter.rect_stroke(box_r, 4.0, stroke, egui::StrokeKind::Inside);
            painter.line_segment([p(0.35, 0.5), p(0.65, 0.5)], stroke);
            painter.line_segment([p(0.55, 0.38), p(0.65, 0.5)], stroke);
            painter.line_segment([p(0.55, 0.62), p(0.65, 0.5)], stroke);
        }
        FluentIcon::ShieldCheck => {
            painter.line_segment([p(0.5, 0.1), p(0.84, 0.24)], stroke);
            painter.line_segment([p(0.84, 0.24), p(0.78, 0.64)], stroke);
            painter.line_segment([p(0.78, 0.64), p(0.5, 0.9)], stroke);
            painter.line_segment([p(0.5, 0.9), p(0.22, 0.64)], stroke);
            painter.line_segment([p(0.22, 0.64), p(0.16, 0.24)], stroke);
            painter.line_segment([p(0.16, 0.24), p(0.5, 0.1)], stroke);
            painter.line_segment([p(0.35, 0.52), p(0.46, 0.64)], stroke);
            painter.line_segment([p(0.46, 0.64), p(0.67, 0.38)], stroke);
        }
        FluentIcon::SortAsc => {
            painter.line_segment([p(0.5, 0.84), p(0.5, 0.16)], stroke);
            painter.line_segment([p(0.26, 0.4), p(0.5, 0.16)], stroke);
            painter.line_segment([p(0.74, 0.4), p(0.5, 0.16)], stroke);
        }
        FluentIcon::SortDesc => {
            painter.line_segment([p(0.5, 0.16), p(0.5, 0.84)], stroke);
            painter.line_segment([p(0.26, 0.6), p(0.5, 0.84)], stroke);
            painter.line_segment([p(0.74, 0.6), p(0.5, 0.84)], stroke);
        }
        FluentIcon::Eye => {
            painter.line_segment([p(0.1, 0.5), p(0.32, 0.26)], stroke);
            painter.line_segment([p(0.32, 0.26), p(0.68, 0.26)], stroke);
            painter.line_segment([p(0.68, 0.26), p(0.9, 0.5)], stroke);
            painter.line_segment([p(0.9, 0.5), p(0.68, 0.74)], stroke);
            painter.line_segment([p(0.68, 0.74), p(0.32, 0.74)], stroke);
            painter.line_segment([p(0.32, 0.74), p(0.1, 0.5)], stroke);
            painter.circle_filled(rect.center(), rect.width() * 0.14, color);
        }
        FluentIcon::Copy => {
            let back = egui::Rect::from_min_max(p(0.14, 0.14), p(0.64, 0.64));
            let front = egui::Rect::from_min_max(p(0.36, 0.36), p(0.86, 0.86));
            painter.rect_stroke(back, 1.5, stroke, egui::StrokeKind::Inside);
            painter.rect_filled(front, 1.5, FLUENT_BG);
            painter.rect_stroke(front, 1.5, stroke, egui::StrokeKind::Inside);
        }
        FluentIcon::AlertTriangle => {
            painter.line_segment([p(0.5, 0.14), p(0.88, 0.84)], stroke);
            painter.line_segment([p(0.88, 0.84), p(0.12, 0.84)], stroke);
            painter.line_segment([p(0.12, 0.84), p(0.5, 0.14)], stroke);
            painter.line_segment([p(0.5, 0.4), p(0.5, 0.62)], stroke);
            painter.circle_filled(p(0.5, 0.74), 1.0_f32, color);
        }
        FluentIcon::Search => {
            painter.circle_stroke(p(0.42, 0.42), rect.width() * 0.27, stroke);
            painter.line_segment([p(0.62, 0.62), p(0.86, 0.86)], stroke);
        }
        FluentIcon::Settings => {
            painter.circle_stroke(rect.center(), rect.width() * 0.22, stroke);
            painter.circle_stroke(rect.center(), rect.width() * 0.36, stroke);
            painter.line_segment([p(0.5, 0.08), p(0.5, 0.2)], stroke);
            painter.line_segment([p(0.5, 0.8), p(0.5, 0.92)], stroke);
            painter.line_segment([p(0.08, 0.5), p(0.2, 0.5)], stroke);
            painter.line_segment([p(0.8, 0.5), p(0.92, 0.5)], stroke);
        }
    }
}

const fn toggle_dir(dir: SortDirection) -> SortDirection {
    match dir {
        SortDirection::Asc => SortDirection::Desc,
        SortDirection::Desc => SortDirection::Asc,
    }
}
