use eframe::egui;

use crate::models::{SortDirection, SortField};
use super::{ExtensionFilter, MovieDbApp, primary_button};

impl MovieDbApp {
    pub(super) fn render_top_bar(&mut self, ctx: &egui::Context) {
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
                        .button("+ Add Movie")
                        .on_hover_text("Select an individual movie file to add")
                        .clicked()
                    {
                        self.pick_movie_file_for_add(ctx);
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

                    let tmdb_label = if self.is_syncing_tmdb {
                        "Syncing TMDB..."
                    } else {
                        "Sync TMDB"
                    };
                    if ui
                        .add_enabled(!self.is_syncing_tmdb, egui::Button::new(tmdb_label))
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
                    if ui
                        .add_enabled(!self.is_validating_files, egui::Button::new(check_label))
                        .on_hover_text("Validate in background that all movie files still exist on disk")
                        .clicked()
                    {
                        self.trigger_file_validation(ctx.clone());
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

                    if !self.duplicate_groups.is_empty() || self.show_duplicates_only {
                        let dup_label = format!("Duplicates ({})", self.duplicate_groups.len());
                        if ui
                            .selectable_label(self.show_duplicates_only, dup_label)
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

                    if self.missing_count > 0 || self.show_missing_only {
                        let missing_label = format!("Missing ({})", self.missing_count);
                        if ui
                            .selectable_label(self.show_missing_only, missing_label)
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
}

const fn toggle_dir(dir: SortDirection) -> SortDirection {
    match dir {
        SortDirection::Asc => SortDirection::Desc,
        SortDirection::Desc => SortDirection::Asc,
    }
}
