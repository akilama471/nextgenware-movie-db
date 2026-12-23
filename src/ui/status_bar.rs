use eframe::egui;

use crate::util::format_file_size;
use super::MovieDbApp;

impl MovieDbApp {
    pub(super) fn render_status_bar(&self, ctx: &egui::Context) {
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
}
