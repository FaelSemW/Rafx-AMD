//! The shader precompiler screen: Kuromi, the bar and the logs.

use eframe::egui::{self, Align, Color32, Layout, RichText};

use crate::app::{CompileState, GameState, RafxApp, human_size};
use crate::runner::RunKind;
use crate::theme;

pub fn show(app: &mut RafxApp, ui: &mut egui::Ui) {
    crate::screens::screen_title(ui, "Shaders");
    let running = app.runner.as_ref().is_some_and(|r| r.kind == RunKind::Precompile);
    let elapsed = app.runner.as_ref().map(|r| r.elapsed()).unwrap_or_default();
    let found = app.game_path().is_some();
    let progress = if running { app.runner.as_ref().map(|r| r.progress) } else { Some(app.last_progress) };
    let (fraction, label, status_color) = match app.compile_state {
        CompileState::Done => (1.0, "concluído".to_owned(), theme::MINT),
        CompileState::Failed => (
            app.last_progress.fraction(),
            "interrompido, veja os logs".to_owned(),
            theme::ROSE,
        ),
        CompileState::Idle => (0.0, "esperando".to_owned(), theme::MUTED),
        CompileState::Running => match progress {
            Some(p) => (p.fraction(), format!("{} feitos · {} na fila", p.made, p.pending), theme::LAVENDER),
            None => (0.0, "iniciando...".to_owned(), theme::LAVENDER),
        },
    };

    ui.columns(2, |cols| {
        theme::card(&mut cols[0], |ui| {
            ui.set_min_height(238.0);
            theme::kuromi_panel(ui, app.kuromi.texture(running), 150.0);
            ui.add_space(10.0);
            theme::progress_bar(ui, fraction, 10.0);
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("{:.0}%", fraction * 100.0)).size(18.0).color(theme::PINK));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(RichText::new(label).size(11.0).color(status_color));
                });
            });
        });

        theme::card(&mut cols[1], |ui| {
            ui.set_min_height(238.0);
            theme::card_title(ui, "Pré-compilação");
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if running {
                    if theme::pill(ui, "Cancelar", false).clicked() {
                        app.cancel_run();
                    }
                    ui.label(
                        RichText::new(format!("{:.0}s", elapsed.as_secs_f64()))
                            .size(12.0)
                            .color(theme::FAINT),
                    );
                } else if theme::pill_state(ui, "Iniciar pré-compilação", true, Some(190.0), found).clicked() {
                    app.start_precompile();
                }
            });
            if !found {
                ui.add_space(4.0);
                ui.label(RichText::new("Configure o jogo na tela inicial primeiro.").size(10.5).color(theme::ROSE));
            }
            ui.add_space(14.0);
            theme::section(ui, "Cache");
            theme::info_row(
                ui,
                "Ocupado",
                &app.cache_bytes.map(human_size).unwrap_or_else(|| "calculando...".to_owned()),
            );
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if theme::pill(ui, "Abrir pasta", false).clicked() {
                    let base = crate::settings::base_dir();
                    let _ = std::fs::create_dir_all(&base);
                    app.open_folder(&base);
                }
                if theme::pill(ui, "Limpar cache", false).clicked() {
                    app.confirm_clear = true;
                }
            });
        });
    });

    ui.add_space(12.0);
    logs(app, ui);
}

fn logs(app: &mut RafxApp, ui: &mut egui::Ui) {
    theme::card(ui, |ui| {
        ui.horizontal(|ui| {
            theme::card_title(ui, "Logs");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if theme::pill(ui, "Limpar", false).clicked() {
                    app.logs.clear();
                }
            });
        });
        let height = (ui.available_height() - 46.0).max(100.0);
        egui::ScrollArea::vertical()
            .max_height(height)
            .auto_shrink([false, false])
            .stick_to_bottom(true)
            .show(ui, |ui| {
                if app.logs.is_empty() {
                    ui.label(
                        RichText::new("Sem logs.")
                            .size(11.5)
                            .color(theme::FAINT),
                    );
                }
                for line in &app.logs {
                    ui.label(RichText::new(line).monospace().size(11.0).color(log_color(line)));
                }
            });
    });
}

fn log_color(line: &str) -> Color32 {
    let upper = line.to_ascii_uppercase();
    if upper.contains("ERROR") || upper.contains("ERRO") || upper.contains("PANIC") {
        theme::ROSE
    } else if upper.contains("WARN") {
        theme::GOLD
    } else if upper.contains("INFO") {
        theme::MUTED
    } else {
        theme::LAVENDER
    }
}

/// The status line under the title, used when the game is still being looked for.
#[allow(dead_code)]
fn game_hint(app: &RafxApp) -> Option<&'static str> {
    match app.game {
        GameState::None => Some("O jogo ainda não foi configurado."),
        GameState::Searching => Some("Procurando o jogo nas unidades..."),
        GameState::Found(_) => None,
    }
}
