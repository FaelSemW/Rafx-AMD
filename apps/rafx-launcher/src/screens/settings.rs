//! Folders, cache, Discord, threads and the about card.

use eframe::egui::{self, RichText};

use crate::app::{RafxApp, human_size};
use crate::theme;

pub fn show(app: &mut RafxApp, ui: &mut egui::Ui) {
    crate::screens::screen_title(ui, "Ajustes");

    ui.columns(2, |cols| {
        theme::card(&mut cols[0], |ui| {
            ui.set_min_height(150.0);
            theme::card_title(ui, "Onde tudo fica");
            let base = crate::settings::base_dir();
            theme::info_row(ui, "Pasta do Rafx", &base.display().to_string());
            theme::info_row(
                ui,
                "Cache de shaders",
                &app.cache_bytes.map(human_size).unwrap_or_else(|| "calculando...".to_owned()),
            );
            theme::info_row(ui, "Configurações do launcher", "launcher-amd.json");
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if theme::pill(ui, "Abrir RafxVictory", false).clicked() {
                    let _ = std::fs::create_dir_all(&base);
                    app.open_folder(&base);
                }
                if theme::pill(ui, "Abrir logs", false).clicked() {
                    let logs = base.join("logs");
                    let _ = std::fs::create_dir_all(&logs);
                    app.open_folder(&logs);
                }
                if theme::pill(ui, "Limpar cache", false).clicked() {
                    app.confirm_clear = true;
                }
            });
        });

        theme::card(&mut cols[1], |ui| {
            ui.set_min_height(150.0);
            theme::card_title(ui, "Discord Rich Presence");
            let changed = theme::toggle(ui, "Mostrar o Rafx no Discord", &mut app.settings.discord).changed();
            if changed {
                app.settings.save();
                app.refresh_discord();
            }
            ui.add_space(6.0);
            ui.label(
                RichText::new("Se a imagem não aparecer: envie assets\\discord\\kuromi_1024.png como asset \"kuromi\" no portal do Discord.")
                    .size(10.0)
                    .color(theme::FAINT),
            );
            ui.add_space(4.0);
            ui.label(RichText::new(crate::settings::REPO_URL).size(10.5).color(theme::LAVENDER));
        });
    });

    ui.add_space(12.0);

    ui.columns(2, |cols| {
        theme::card(&mut cols[0], |ui| {
            ui.set_min_height(150.0);
            theme::card_title(ui, "Desempenho");
            let mut changed = false;
            theme::section(ui, "Threads da compilação de shaders");
            ui.horizontal_wrapped(|ui| {
                let width = (ui.available_width() - 32.0) / 5.0;
                for choice in [
                    crate::settings::CompileThreads::Auto,
                    crate::settings::CompileThreads::Low,
                    crate::settings::CompileThreads::Medium,
                    crate::settings::CompileThreads::High,
                    crate::settings::CompileThreads::Max,
                ] {
                    if theme::segment(ui, choice.label(), app.settings.compile_threads == choice, width).clicked() {
                        app.settings.compile_threads = choice;
                        changed = true;
                    }
                }
            });
            ui.add_space(8.0);
            theme::section(ui, "Threads de gravação do jogo");
            ui.horizontal_wrapped(|ui| {
                let width = (ui.available_width() - 32.0) / 5.0;
                for choice in [
                    crate::settings::RecordThreads::Auto,
                    crate::settings::RecordThreads::Five,
                    crate::settings::RecordThreads::Six,
                    crate::settings::RecordThreads::Seven,
                    crate::settings::RecordThreads::Eight,
                ] {
                    if theme::segment(ui, choice.label(), app.settings.record_threads == choice, width).clicked() {
                        app.settings.record_threads = choice;
                        changed = true;
                    }
                }
            });
            if changed {
                app.settings.save();
            }
            ui.add_space(6.0);
            ui.label(
                RichText::new("Menos threads ajudam em processadores de 4 a 8 núcleos; Automático deixa o Rafx decidir.")
                    .size(10.0)
                    .color(theme::FAINT),
            );
        });

        theme::card(&mut cols[1], |ui| {
            ui.set_min_height(150.0);
            theme::card_title(ui, "Dentro do jogo");
            theme::info_row(ui, "F9", "liga e desliga o painel de performance");
            theme::info_row(ui, "F10", "abre o menu de configurações");
            theme::info_row(ui, "F10 > HUD", "tamanho do painel e das infos");
            theme::info_row(ui, "F7", "primeira pessoa");
            theme::info_row(ui, "Backspace", "menu do MFG Unlocker");
        });
    });

    ui.add_space(12.0);

    theme::card(ui, |ui| {
        ui.set_min_height(104.0);
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(egui::vec2(34.0, 34.0), egui::Sense::hover());
            theme::paint_image(ui, rect, app.kuromi.texture(false));
            ui.vertical(|ui| {
                ui.label(RichText::new("Rafx").font(theme::display(24.0)).color(theme::TEXT));
                ui.label(RichText::new("0.1.0 · Windows").size(10.5).color(theme::MUTED));
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(RichText::new("Kuromi é uma personagem da Sanrio.").size(10.0).color(theme::FAINT));
            });
        });
        ui.add_space(6.0);
        ui.label(RichText::new("GPL-3.0-or-later").size(11.0).color(theme::FAINT));
        ui.label(RichText::new(crate::settings::REPO_URL).size(10.5).color(theme::LAVENDER));
    });
}
