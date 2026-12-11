//! The launcher's screens.

pub mod home;
pub mod settings;
pub mod shaders;

use eframe::egui::{self, Align, Layout, RichText, Sense, vec2};

use crate::app::{GpuTab, RafxApp};
use crate::theme;

/// The bar under every screen: what is running on the left, what can be
/// started on the right.
pub fn bottom_bar(app: &mut RafxApp, ui: &mut egui::Ui) {
    ui.horizontal_centered(|ui| {
        if let Some(runner) = &app.runner {
            ui.label(RichText::new(runner.kind.label()).size(12.5).color(theme::LAVENDER));
            let (rect, _) = ui.allocate_exact_size(vec2(150.0, 6.0), Sense::hover());
            let painter = ui.painter();
            painter.rect_filled(rect, 3.0, theme::alpha(theme::BORDER, 160));
            let fill = egui::Rect::from_min_size(rect.min, vec2(rect.width() * runner.progress.fraction(), rect.height()));
            painter.rect_filled(fill, 3.0, theme::PINK);
            ui.label(
                RichText::new(format!("{:.0}%", runner.progress.fraction() * 100.0))
                    .size(12.0)
                    .color(theme::MUTED),
            );
        } else {
            ui.label(RichText::new("Pronto.").size(12.5).color(theme::MUTED));
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if app.runner.is_some() {
                if theme::pill_sized(ui, "Cancelar", false, Some(120.0)).clicked() {
                    app.cancel_run();
                }
            } else {
                let found = app.game_path().is_some();
                if theme::pill_state(ui, "Iniciar AMD", true, Some(140.0), found).clicked() {
                    app.start_play(GpuTab::Amd);
                }
                if theme::pill_state(ui, "Pré-compilar shaders", false, Some(190.0), found).clicked() {
                    app.start_precompile();
                }
            }
        });
    });
}

/// The heading every screen starts with.
pub fn screen_title(ui: &mut egui::Ui, title: &str) {
    ui.label(RichText::new(title).font(theme::display(32.0)).color(theme::TEXT));
    ui.add_space(10.0);
}
