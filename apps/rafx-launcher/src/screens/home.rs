//! The first screen: welcome, the game, the console and input choice, this
//! PC and the NVIDIA shader heap.

use eframe::egui::{self, Align2, Color32, CornerRadius, RichText, Sense, Stroke, StrokeKind, pos2, vec2};

use crate::app::{GameState, RafxApp};
use crate::settings::{Console, InputKind};
use crate::theme::{self, body};

pub fn show(app: &mut RafxApp, ui: &mut egui::Ui) {
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        hero(app, ui);
        ui.add_space(12.0);
        ui.columns(2, |cols| {
            game_card(app, &mut cols[0]);
            quick_card(app, &mut cols[1]);
        });
        ui.add_space(12.0);
        ui.columns(2, |cols| {
            pc_card(app, &mut cols[0]);
            gpu_card(app, &mut cols[1]);
        });
        ui.add_space(12.0);
        start_card(app, ui);
    });
}

fn seg_row<T: PartialEq + Copy>(
    ui: &mut egui::Ui,
    label: &str,
    options: &[(T, &str)],
    value: &mut T,
) -> bool {
    theme::section(ui, label);
    let mut changed = false;
    for chunk in options.chunks(3) {
        ui.horizontal(|ui| {
            let gaps = 8.0 * (chunk.len().saturating_sub(1)) as f32;
            let width = (ui.available_width() - gaps) / chunk.len() as f32;
            for &(option, text) in chunk {
                if theme::segment(ui, text, *value == option, width).clicked() {
                    *value = option;
                    changed = true;
                }
            }
        });
    }
    ui.add_space(6.0);
    changed
}

/// The start options: the same ones the package's `options.ini` and
/// `series-*.cmd` scripts take.
fn start_card(app: &mut RafxApp, ui: &mut egui::Ui) {
    use crate::settings::{FpsCap, Resolution, Upscaler, UpscalerScale};

    theme::card(ui, |ui| {
        ui.horizontal(|ui| {
            theme::card_title(ui, "Iniciar");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if theme::pill(ui, "Series S + Stream 2500", false).clicked() {
                    app.settings.console = Console::SeriesS;
                    app.settings.start.series_s();
                    app.settings.save();
                }
                if theme::pill(ui, "Series X padrão", false).clicked() {
                    app.settings.console = Console::SeriesX;
                    app.settings.start.series_x();
                    app.settings.save();
                }
            });
        });
        let budget = if app.settings.start.stream_budget == 0 {
            "stream padrão".to_owned()
        } else {
            format!("stream {}", app.settings.start.stream_budget)
        };
        ui.label(
            RichText::new(format!(
                "{} fps · {} · {} · {} · {}",
                app.settings.start.fps.label(),
                app.settings.start.resolution.label(),
                app.settings.start.upscaler.label(),
                app.settings.start.scale.label(),
                budget
            ))
            .size(10.0)
            .color(theme::FAINT),
        );
        ui.add_space(8.0);
        let mut changed = false;
        ui.columns(2, |cols| {
            changed |= seg_row(
                &mut cols[0],
                "FPS",
                &[
                    (FpsCap::Title, "Padrão"),
                    (FpsCap::Fps30, "30"),
                    (FpsCap::Fps40, "40"),
                    (FpsCap::Fps60, "60"),
                ],
                &mut app.settings.start.fps,
            );
            changed |= seg_row(
                &mut cols[0],
                "Resolução",
                &[
                    (Resolution::Title, "Padrão"),
                    (Resolution::P720, "720p"),
                    (Resolution::P936, "936p"),
                    (Resolution::P1080, "1080p"),
                    (Resolution::P1440, "1440p"),
                    (Resolution::Uhd4k, "4K"),
                ],
                &mut app.settings.start.resolution,
            );
            changed |= seg_row(
                &mut cols[0],
                "Upscaler",
                &[
                    (Upscaler::Title, "Padrão"),
                    (Upscaler::Off, "Desligado"),
                    (Upscaler::Dlss, "DLSS"),
                    (Upscaler::Fsr, "FSR"),
                    (Upscaler::Ditto, "DittoSR"),
                ],
                &mut app.settings.start.upscaler,
            );
            changed |= seg_row(
                &mut cols[1],
                "Escala do upscaler",
                &[
                    (UpscalerScale::Auto, "Auto"),
                    (UpscalerScale::Native, "Nativo"),
                    (UpscalerScale::Quality, "Qualidade"),
                    (UpscalerScale::Balanced, "Equilibrado"),
                    (UpscalerScale::Performance, "Desempenho"),
                    (UpscalerScale::Ultra, "Ultra"),
                ],
                &mut app.settings.start.scale,
            );
            let budgets: Vec<(u32, &str)> = crate::settings::STREAM_BUDGETS
                .iter()
                .copied()
                .zip(["Padrão", "1500", "2000", "2500", "3000"])
                .collect();
            changed |= seg_row(&mut cols[1], "Stream budget (MB)", &budgets, &mut app.settings.start.stream_budget);
            cols[1].label(
                RichText::new("Menos MB = menos VRAM; 2500 é o recomendado para 8-12 GB.")
                    .size(10.0)
                    .color(theme::FAINT),
            );
        });
        if changed {
            app.settings.save();
        }
    });
}

fn hero(app: &RafxApp, ui: &mut egui::Ui) {
    let height = 152.0;
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    let painter = ui.painter().clone();
    let steps = 48;
    for i in 0..steps {
        let t = i as f32 / (steps - 1) as f32;
        let color = theme::mix(theme::CARD_TOP, theme::PURPLE_DEEP, t * 0.75);
        let x0 = rect.left() + rect.width() * i as f32 / steps as f32;
        let x1 = rect.left() + rect.width() * (i + 1) as f32 / steps as f32;
        painter.rect_filled(
            egui::Rect::from_min_max(pos2(x0, rect.top()), pos2(x1 + 0.5, rect.bottom())),
            0.0,
            color,
        );
    }
    painter.rect_stroke(rect, theme::RADIUS, Stroke::new(1.0, theme::BORDER), StrokeKind::Inside);

    let kuromi = app.kuromi.texture(false);
    let size = kuromi.resolution_vec2();
    let scale = (height - 18.0) / size.y;
    let image = egui::Rect::from_center_size(pos2(rect.right() - 84.0, rect.center().y + 8.0), size * scale);
    painter.image(
        kuromi.id(),
        image,
        egui::Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
        Color32::WHITE,
    );

    let left = rect.left() + 22.0;
    painter.text(
        pos2(left, rect.top() + 34.0),
        Align2::LEFT_TOP,
        "Bem-vindo ao RAFx AMD",
        theme::display(30.0),
        theme::TEXT,
    );
    let status = match &app.game {
        GameState::Found(_) => ("Jogo detectado", theme::MINT),
        GameState::Searching => ("Procurando o jogo...", theme::GOLD),
        GameState::None => ("Jogo não encontrado", theme::ROSE),
    };
    let font = body(11.5);
    let galley = painter.layout_no_wrap(status.0.to_owned(), font, status.1);
    let chip = egui::Rect::from_min_size(
        pos2(left, rect.top() + 104.0),
        galley.size() + vec2(20.0, 8.0),
    );
    painter.rect_filled(chip, CornerRadius::same(9), theme::alpha(status.1, 26));
    painter.rect_stroke(chip, CornerRadius::same(9), Stroke::new(1.0, theme::alpha(status.1, 90)), StrokeKind::Inside);
    painter.galley(chip.min + vec2(10.0, 4.0), galley, status.1);
}

fn game_card(app: &mut RafxApp, ui: &mut egui::Ui) {
    theme::card(ui, |ui| {
        ui.set_min_height(150.0);
        theme::card_title(ui, "Jogo");
        match &app.game {
            GameState::Found(path) => {
                theme::status_dot(ui, theme::MINT, "game_scarlett_master.exe detectado");
                let full = path.display().to_string();
                let short = truncate_middle(&full, 46);
                ui.label(RichText::new(short).monospace().size(11.0).color(theme::MUTED))
                    .on_hover_text(full);
            }
            GameState::Searching => {
                theme::status_dot(ui, theme::GOLD, "Procurando nas unidades...");
                ui.label(RichText::new("Aguarde, a busca roda em segundo plano.").size(11.0).color(theme::FAINT));
            }
            GameState::None => {
                theme::status_dot(ui, theme::ROSE, "Não encontrado");
                ui.label(RichText::new("Aponte a pasta do jogo para liberar o Rafx.").size(11.0).color(theme::FAINT));
            }
        }
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            if theme::pill(ui, "Detectar", false).clicked() {
                app.start_search();
            }
            if theme::pill(ui, "Procurar...", false).clicked() {
                app.pick_game();
            }
            if let Some(path) = app.game_path().cloned() {
                if theme::pill(ui, "Abrir pasta", false).clicked() {
                    app.open_folder(&crate::settings::game_dir(&path));
                }
            }
        });
    });
}

fn quick_card(app: &mut RafxApp, ui: &mut egui::Ui) {
    theme::card(ui, |ui| {
        ui.set_min_height(150.0);
        theme::card_title(ui, "Como você joga");
        theme::section(ui, "Console");
        ui.horizontal(|ui| {
            let width = (ui.available_width() - 8.0) / 2.0;
            if theme::segment(ui, "Series S", app.settings.console == Console::SeriesS, width).clicked() {
                app.settings.console = Console::SeriesS;
                app.settings.save();
            }
            if theme::segment(ui, "Series X", app.settings.console == Console::SeriesX, width).clicked() {
                app.settings.console = Console::SeriesX;
                app.settings.save();
            }
        });
        ui.add_space(8.0);
        theme::section(ui, "Entrada");
        ui.horizontal(|ui| {
            let width = (ui.available_width() - 16.0) / 3.0;
            for (kind, label) in [
                (InputKind::Controller, "Controle"),
                (InputKind::Keyboard, "Teclado"),
                (InputKind::PlayStation, "PS5"),
            ] {
                if theme::segment(ui, label, app.settings.input == kind, width).clicked() {
                    app.settings.input = kind;
                    app.settings.save();
                }
            }
        });
        ui.add_space(6.0);
        ui.label(RichText::new(app.settings.input.label()).size(11.0).color(theme::FAINT));
        let vram = app.system.vram_mb();
        if vram >= 1024 {
            let recommended = if vram <= 10 * 1024 { Console::SeriesS } else { Console::SeriesX };
            ui.label(
                RichText::new(format!(
                    "Com {:.0} GB de VRAM o recomendado é o perfil {}.",
                    vram as f64 / 1024.0,
                    match recommended { Console::SeriesS => "Series S", Console::SeriesX => "Series X" }
                ))
                .size(10.0)
                .color(theme::FAINT),
            );
        }
    });
}

fn pc_card(app: &mut RafxApp, ui: &mut egui::Ui) {
    theme::card(ui, |ui| {
        ui.set_min_height(150.0);
        theme::card_title(ui, "Seu PC");
        theme::info_row(ui, "Processador", &app.system.cpu);
        theme::info_row(ui, "Núcleos", &format!("{} threads", app.system.threads));
        theme::info_row(ui, "Memória RAM", &format!("{:.1} GB", app.system.ram_mb as f64 / 1024.0));
        let gpu = app.system.gpu().map(|g| g.name.clone()).unwrap_or_else(|| "não detectada".to_owned());
        theme::info_row(ui, "Placa de vídeo", &gpu);
        theme::info_row(ui, "VRAM", &format!("{:.1} GB", app.system.vram_mb() as f64 / 1024.0));
        theme::info_row(ui, "Sistema", &app.system.os);
    });
}

fn gpu_card(app: &mut RafxApp, ui: &mut egui::Ui) {
    theme::card(ui, |ui| {
        ui.set_min_height(150.0);
        ui.horizontal(|ui| {
            theme::card_title(ui, "Placa de vídeo");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                theme::chip(ui, &format!("{} detectada", app.system.vendor().label()), theme::MINT);
            });
        });
        ui.add_space(8.0);
        amd_body(app, ui);
    });
}

fn nvidia_body(app: &mut RafxApp, ui: &mut egui::Ui) {
    ui.label(
        RichText::new("Shader heap do driver: evita o Device Lost (0x887A0005).")
            .size(11.0)
            .color(theme::FAINT),
    );
    let current = match app.heap_actual {
        Some(mb) => format!("{mb} MB"),
        None => "verificando...".to_owned(),
    };
    theme::info_row(ui, "Heap atual do driver", &current);
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        if theme::pill(ui, "1024 MB", false).clicked() {
            app.nv_profile(1024);
        }
        if theme::pill(ui, "2048 MB", false).clicked() {
            app.nv_profile(2048);
        }
    });
    ui.add_space(4.0);
    let recommended = if app.system.vram_mb() > 0 && app.system.vram_mb() <= 10 * 1024 { 1024 } else { 2048 };
    ui.label(RichText::new(format!("Recomendado para a sua VRAM: {recommended} MB.")).size(10.5).color(theme::FAINT));
    ui.label(RichText::new("Pede permissão de administrador.").size(10.5).color(theme::FAINT));
}

fn amd_body(app: &mut RafxApp, ui: &mut egui::Ui) {
    let mut changed = false;
    theme::section(ui, "Atualização AMD");
    ui.label(
        RichText::new("Correções para RDNA 2/3/4, FSR e estabilidade do amdxc64.")
            .size(11.0)
            .color(theme::FAINT),
    );
    ui.add_space(4.0);
    changed |= theme::toggle(ui, "Radeon Anti-Lag 2", &mut app.settings.amd_antilag).changed();
    changed |= theme::toggle(ui, "Heap de views ilimitado (teste)", &mut app.settings.view_heap_uncapped).changed();
    if changed {
        app.settings.save();
    }
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        theme::status_dot(
            ui,
            if crate::deps::fsr_present() { theme::MINT } else { theme::GOLD },
            if crate::deps::fsr_present() { "FSR instalado" } else { "FSR não instalado" },
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if app.dep_rx.is_none() && theme::pill(ui, "Baixar FSR", false).clicked() {
                app.download_fsr();
            }
        });
    });
    ui.horizontal(|ui| {
        theme::status_dot(
            ui,
            if crate::deps::dlss_present() { theme::MINT } else { theme::GOLD },
            if crate::deps::dlss_present() { "DLSS instalado" } else { "DLSS n?o instalado" },
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if app.dep_rx.is_none() && theme::pill(ui, "Baixar DLSS", false).clicked() {
                app.download_dlss();
            }
        });
    });
    ui.add_space(2.0);
    ui.label(RichText::new("Aplicado quando o jogo abre. O heap ilimitado pode deixar a iluminação preta em algumas placas.").size(10.5).color(theme::FAINT));
}

fn truncate_middle(text: &str, max: usize) -> String {
    let count = text.chars().count();
    if count <= max {
        return text.to_owned();
    }
    let keep = max.saturating_sub(3);
    let head = keep / 2;
    let tail = keep - head;
    let start: String = text.chars().take(head).collect();
    let end: String = text.chars().skip(count - tail).collect();
    format!("{start}...{end}")
}

