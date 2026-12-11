//! The launcher's state and the window around the screens.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, Layout, Margin, RichText, Sense, Stroke,
    pos2, vec2,
};

use crate::kuromi::Kuromi;
use crate::runner::{RunKind, Runner};
use crate::settings::{self, Settings};
use crate::system::{self, SystemInfo};
use crate::{game, screens, theme};

/// How many log lines the launcher keeps.
const LOG_LINES: usize = 2000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Home,
    Shaders,
    Settings,
}

impl Screen {
    pub fn label(self) -> &'static str {
        match self {
            Screen::Home => "Início",
            Screen::Shaders => "Shaders",
            Screen::Settings => "Ajustes",
        }
    }
}

pub enum GameState {
    None,
    Searching,
    Found(PathBuf),
}

pub struct Toast {
    pub text: String,
    pub error: bool,
    pub until: Instant,
}

/// Where the last shader precompilation stands, kept after it ends so the
/// bar and the Kuromi do not jump back to zero.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum CompileState {
    Idle,
    Running,
    Done,
    Failed,
}

/// Which GPU maker's settings the card shows.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum GpuTab {
    Nvidia,
    Amd,
}

pub struct RafxApp {
    pub screen: Screen,
    pub settings: Settings,
    pub system: SystemInfo,
    pub game: GameState,
    search: Option<Receiver<Option<PathBuf>>>,
    pub runner: Option<Runner>,
    pub logs: VecDeque<String>,
    pub kuromi: Kuromi,
    pub toast: Option<Toast>,
    pub cache_bytes: Option<u64>,
    cache_rx: Option<Receiver<u64>>,
    pub confirm_clear: bool,
    pub confirm_reset: bool,
    pub compile_state: CompileState,
    pub last_progress: crate::runner::Progress,
    pub gpu_tab: GpuTab,
    discord: crate::discord::Discord,
    presence_start: u64,
    pub profile_rx: Option<Receiver<crate::runner::ProfileEvent>>,
    pub dep_rx: Option<Receiver<String>>,
    profile_asked: Option<u32>,
    /// The shader heap the NVIDIA driver gives the runtime now, in MiB, once read.
    pub heap_actual: Option<u32>,
    heap_rx: Option<Receiver<Option<u32>>>,
    /// The launcher asks for the recommended heap once a session, never in a loop.
    heap_auto_tried: bool,
}

impl RafxApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        crate::bundle::ensure_runtime();
        theme::install_fonts(&cc.egui_ctx);
        theme::apply_style(&cc.egui_ctx);
        let settings = Settings::load();
        let system = system::detect();
        let game = match &settings.game_exe {
            Some(exe) if exe.is_file() && system::is_game_exe(exe) => GameState::Found(exe.clone()),
            _ => GameState::None,
        };
        let gpu_tab = GpuTab::Amd;
        let mut app = RafxApp {
            screen: Screen::Home,
            settings,
            system,
            game,
            search: None,
            runner: None,
            logs: VecDeque::new(),
            kuromi: Kuromi::new(&cc.egui_ctx),
            toast: None,
            cache_bytes: None,
            cache_rx: None,
            confirm_clear: false,
            confirm_reset: false,
            compile_state: CompileState::Idle,
            last_progress: crate::runner::Progress::default(),
            gpu_tab,
            discord: crate::discord::Discord::start(),
            presence_start: crate::discord::unix_ms(),
            profile_rx: None,
            dep_rx: None,
            profile_asked: None,
            heap_actual: None,
            heap_rx: None,
            heap_auto_tried: false,
        };
        if app.game_path().is_none() {
            app.start_search();
        }
        app.measure_cache();
        app.refresh_discord();
        // A screen can be asked for from outside (a shortcut, or a capture).
        app.screen = match std::env::var("RAFX_LAUNCHER_SCREEN").as_deref() {
            Ok("shaders") => Screen::Shaders,
            Ok("settings") => Screen::Settings,
            _ => Screen::Home,
        };
        app
    }

    pub fn game_path(&self) -> Option<&PathBuf> {
        match &self.game {
            GameState::Found(path) => Some(path),
            _ => None,
        }
    }

    pub fn notify(&mut self, text: impl Into<String>, error: bool) {
        self.toast = Some(Toast {
            text: text.into(),
            error,
            until: Instant::now() + Duration::from_secs(5),
        });
    }

    pub fn push_log(&mut self, line: String) {
        self.logs.push_back(strip_ansi(&line));
        while self.logs.len() > LOG_LINES {
            self.logs.pop_front();
        }
    }

    pub fn set_game(&mut self, path: PathBuf) {
        self.settings.game_exe = Some(path.clone());
        self.settings.save();
        self.game = GameState::Found(path);
    }

    pub fn start_search(&mut self) {
        if self.search.is_some() {
            return;
        }
        self.game = GameState::Searching;
        self.search = Some(game::spawn_search());
    }

    pub fn pick_game(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .set_title("Escolha o game_scarlett_master.exe")
            .add_filter("Executável do jogo", &["exe"])
            .pick_file()
        {
            if system::is_game_exe(&path) {
                self.set_game(path);
                self.notify("Jogo configurado.", false);
            } else {
                self.notify("Esse arquivo não é o game_scarlett_master.exe.", true);
            }
        }
    }

    pub fn start_play(&mut self, vendor: GpuTab) {
        if self.runner.is_some() {
            return;
        }
        let Some(game) = self.game_path().cloned() else { return };
        self.gpu_tab = vendor;
        let amd = vendor == GpuTab::Amd;
        match Runner::play(&game, &self.settings, amd) {
            Ok(runner) => {
                self.push_log(format!("[rafx] abrindo o jogo com {}...", if amd { "AMD" } else { "NVIDIA" }));
                self.runner = Some(runner);
                self.refresh_discord();
            }
            Err(e) => self.notify(format!("Não consegui abrir o jogo: {e}"), true),
        }
    }

    pub fn start_precompile(&mut self) {
        if self.runner.is_some() {
            return;
        }
        let Some(game) = self.game_path().cloned() else { return };
        match Runner::precompile(&game, &self.settings, true) {
            Ok(runner) => {
                self.push_log("[rafx] pré-compilando shaders...".to_owned());
                self.runner = Some(runner);
                self.compile_state = CompileState::Running;
                self.last_progress = crate::runner::Progress::default();
                self.screen = Screen::Shaders;
                self.refresh_discord();
            }
            Err(e) => self.notify(format!("Não consegui pré-compilar: {e}"), true),
        }
    }

    pub fn cancel_run(&mut self) {
        if let Some(runner) = &mut self.runner {
            runner.kill();
            if runner.kind == RunKind::Precompile {
                self.compile_state = CompileState::Idle;
            }
            self.push_log("[rafx] cancelado.".to_owned());
        }
        self.refresh_discord();
    }

    /// Tells Discord what the launcher is doing, if the user asked for it.
    pub fn refresh_discord(&mut self) {
        if !self.settings.discord {
            self.discord.clear();
            return;
        }
        let doing = match self.compile_state {
            CompileState::Running => "Pré-compilando shaders",
            _ if self.runner.is_some() => "Jogando",
            _ => "Rafx",
        };
        self.discord.set(crate::discord::Activity {
            details: doing.to_owned(),
            state: "RAFx AMD".to_owned(),
            image: "kuromi".to_owned(),
            image_text: "Rafx".to_owned(),
            button_label: "Baixar no GitHub".to_owned(),
            button_url: crate::settings::REPO_URL.to_owned(),
            start_ms: self.presence_start,
        });
    }

    pub fn nv_profile(&mut self, heap_mb: u32) {
        if self.profile_rx.is_some() {
            self.notify("Já tem um pedido de perfil NVIDIA em andamento.", true);
            return;
        }
        let extra = self
            .game_path()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .map(str::to_owned);
        let (tx, rx) = std::sync::mpsc::channel();
        self.profile_rx = Some(rx);
        self.profile_asked = Some(heap_mb);
        crate::runner::nv_profile(heap_mb, extra, tx);
        self.notify(format!("Pedindo permissão de administrador para {heap_mb} MB..."), false);
    }

    /// Fetches AMD's FidelityFX files for FSR (from AMD's GitHub) in a thread.
    pub fn download_fsr(&mut self) {
        if self.dep_rx.is_some() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        self.dep_rx = Some(rx);
        crate::deps::download_fsr(tx);
    }

    /// Fetches the DLSS files (from NVIDIA's GitHub) in a thread.
    pub fn download_dlss(&mut self) {
        if self.dep_rx.is_some() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        self.dep_rx = Some(rx);
        crate::deps::download_dlss(tx);
    }

    pub fn measure_cache(&mut self) {
        if self.cache_rx.is_some() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(folder_size(&settings::base_dir().join("cache-amd")));
        });
        self.cache_rx = Some(rx);
    }

    pub fn clear_cache(&mut self) {
        let base = settings::base_dir();
        let mut removed = false;
        for sub in ["cache-amd"] {
            removed |= std::fs::remove_dir_all(base.join(sub)).is_ok();
        }
        self.push_log(if removed {
            "[rafx] cache apagado; os shaders serão compilados de novo na próxima vez.".to_owned()
        } else {
            "[rafx] não havia cache para apagar.".to_owned()
        });
        self.measure_cache();
        self.confirm_clear = false;
    }

    /// Deletes the title's settings file: the F10 values go back to the
    /// title's own defaults (saves are untouched).
    pub fn reset_game_settings(&mut self) {
        let mut removed = 0;
        if let Ok(entries) = std::fs::read_dir(settings::base_dir().join("data")) {
            for entry in entries.flatten() {
                if std::fs::remove_file(entry.path().join("settings.ini")).is_ok() {
                    removed += 1;
                }
            }
        }
        self.push_log(if removed > 0 {
            "[rafx] configurações do jogo restauradas ao padrão; abra o jogo de novo.".to_owned()
        } else {
            "[rafx] não havia configurações do jogo para restaurar.".to_owned()
        });
        self.confirm_reset = false;
    }

    pub fn open_folder(&self, path: &Path) {
        #[cfg(windows)]
        {
            let _ = std::process::Command::new("explorer").arg(path).spawn();
        }
        #[cfg(not(windows))]
        {
            let _ = path;
        }
    }

    fn poll_background(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.search {
            if let Ok(result) = rx.try_recv() {
                self.search = None;
                match result {
                    Some(path) => {
                        self.set_game(path);
                        self.notify("Achei o jogo sozinho!", false);
                    }
                    None => {
                        if matches!(self.game, GameState::Searching) {
                            self.game = GameState::None;
                        }
                        self.notify("Não achei o jogo nas unidades. Aponte a pasta manualmente.", true);
                    }
                }
            }
        }
        if let Some(rx) = &self.cache_rx {
            if let Ok(size) = rx.try_recv() {
                self.cache_bytes = Some(size);
                self.cache_rx = None;
            }
        }
        if let Some(rx) = &self.heap_rx {
            match rx.try_recv() {
                Ok(read) => {
                    self.heap_rx = None;
                    self.heap_actual = read;
                    // Below what the card needs: ask for it once (one administrator
                    // prompt); it takes effect the next time the game opens.
                    let wanted = crate::runner::recommended_heap_mb(self.system.vram_mb());
                    if read.is_some_and(|mb| mb < wanted) && !self.heap_auto_tried && self.profile_rx.is_none() {
                        self.heap_auto_tried = true;
                        self.push_log(format!(
                            "[rafx] shader heap da NVIDIA em {} MB; ajustando para {wanted} MB.",
                            read.unwrap_or(0)
                        ));
                        self.nv_profile(wanted);
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => ctx.request_repaint_after(Duration::from_millis(200)),
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.heap_rx = None,
            }
        }
        if let Some(rx) = &self.profile_rx {
            match rx.try_recv() {
                Ok(event) => {
                    self.profile_rx = None;
                    let asked = self.profile_asked.take().unwrap_or(0);
                    match event {
                        crate::runner::ProfileEvent::Done(0) => {
                            self.settings.heap_mb = asked;
                            self.heap_actual = Some(asked);
                            self.settings.save();
                            self.notify(format!("Perfil NVIDIA aplicado ({asked} MB)."), false);
                        }
                        crate::runner::ProfileEvent::Done(code) => self.notify(
                            format!("O perfil NVIDIA falhou (código {code}). Tente rodar como administrador."),
                            true,
                        ),
                        crate::runner::ProfileEvent::Cancelled => {
                            self.notify("Pedido de administrador cancelado.", true)
                        }
                        crate::runner::ProfileEvent::Failed(e) => self.notify(e, true),
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => ctx.request_repaint_after(Duration::from_millis(200)),
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.profile_rx = None,
            }
        }
        let mut fsr_line = None;
        if let Some(rx) = &self.dep_rx {
            match rx.try_recv() {
                Ok(line) => fsr_line = Some(line),
                Err(std::sync::mpsc::TryRecvError::Empty) => ctx.request_repaint_after(Duration::from_millis(250)),
                Err(std::sync::mpsc::TryRecvError::Disconnected) => fsr_line = Some(String::new()),
            }
        }
        if let Some(line) = fsr_line {
            if line.is_empty() {
                self.dep_rx = None;
            } else {
                let last = line.contains("pronto") || line.starts_with("Falhou") || line.contains("descartado");
                self.push_log(format!("[deps] {line}"));
                if last {
                    self.dep_rx = None;
                    self.notify("Download terminou; veja os logs.", false);
                }
            }
        }
        let mut polled = None;
        if let Some(runner) = &mut self.runner {
            let kind = runner.kind;
            let (lines, exit) = runner.poll();
            self.last_progress = runner.progress;
            polled = Some((kind, lines, exit));
        }
        if let Some((kind, lines, exit)) = polled {
            for line in lines {
                self.push_log(line);
            }
            if let Some(code) = exit {
                self.runner = None;
                self.measure_cache();
                self.refresh_discord();
                match (kind, code) {
                    (RunKind::Precompile, 0) => {
                        self.compile_state = CompileState::Done;
                        self.notify("Shaders compilados e guardados no cache.", false)
                    }
                    (RunKind::Precompile, code) => {
                        self.compile_state = CompileState::Failed;
                        self.notify(format!("A pré-compilação terminou com código {code}."), true)
                    }
                    (RunKind::Play, code) => {
                        self.push_log(format!("[rafx] o jogo foi encerrado (código {code})."));
                    }
                }
            }
        }
        if self.runner.is_some() || self.search.is_some() {
            ctx.request_repaint_after(Duration::from_millis(120));
        }
        if let Some(toast) = &self.toast {
            if Instant::now() > toast.until {
                self.toast = None;
            } else {
                ctx.request_repaint_after(Duration::from_millis(200));
            }
        }
    }

    fn titlebar(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        ui.horizontal_centered(|ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::hover());
            theme::paint_image(ui, rect, self.kuromi.texture(false));
            ui.label(RichText::new("RAFx AMD").font(theme::display(20.0)).color(theme::PINK));

            let buttons = 3.0 * 30.0;
            let drag_width = (ui.available_width() - buttons - 8.0).max(0.0);
            let (drag_rect, drag) = ui.allocate_exact_size(vec2(drag_width, 28.0), Sense::click_and_drag());
            if drag.drag_started() {
                ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
            }
            if drag.double_clicked() {
                let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
            }
            let _ = drag_rect;

            if window_button(ui, WinButton::Minimize).clicked() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
            }
            if window_button(ui, WinButton::Maximize).clicked() {
                let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
            }
            if window_button(ui, WinButton::Close).clicked() {
                if self.runner.is_some() {
                    self.cancel_run();
                }
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        });
    }

    fn sidebar(&mut self, ui: &mut egui::Ui) {
        ui.add_space(16.0);
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(42.0, 42.0), Sense::hover());
            theme::paint_image(ui, rect, self.kuromi.texture(false));
            ui.vertical(|ui| {
                ui.label(RichText::new("RAFx AMD").font(theme::display(26.0)).color(theme::TEXT));
                ui.label(RichText::new("0.1").size(10.0).color(theme::MUTED));
            });
        });
        ui.add_space(30.0);
        for screen in [Screen::Home, Screen::Shaders, Screen::Settings] {
            if self.nav_item(ui, screen).clicked() {
                self.screen = screen;
            }
            ui.add_space(4.0);
        }
        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            ui.add_space(16.0);
            ui.label(RichText::new("Rafx 0.1.0").size(10.5).color(theme::FAINT));
        });
    }

    fn nav_item(&self, ui: &mut egui::Ui, screen: Screen) -> egui::Response {
        let selected = self.screen == screen;
        let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::click());
        let painter = ui.painter();
        if selected {
            painter.rect_filled(rect, CornerRadius::same(11), theme::alpha(theme::PINK, 24));
            painter.rect_stroke(
                rect,
                CornerRadius::same(11),
                Stroke::new(1.0, theme::alpha(theme::PINK, 70)),
                egui::StrokeKind::Inside,
            );
        } else if response.hovered() {
            painter.rect_filled(rect, CornerRadius::same(11), theme::alpha(theme::PURPLE_DEEP, 60));
        }
        let color = if selected { theme::PINK } else { theme::MUTED };
        theme::star(painter, pos2(rect.left() + 20.0, rect.center().y), 5.0, color);
        painter.text(
            pos2(rect.left() + 36.0, rect.center().y),
            Align2::LEFT_CENTER,
            screen.label(),
            theme::body(14.0),
            color,
        );
        if response.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        response
    }
}

impl eframe::App for RafxApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        theme::paint_backdrop(ui);
        self.poll_background(&ctx);

        egui::Panel::top("titlebar")
            .exact_size(44.0)
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(Color32::TRANSPARENT)
                    .inner_margin(Margin { left: 14, right: 10, top: 8, bottom: 4 }),
            )
            .show(ui, |ui| self.titlebar(ui));

        egui::Panel::left("nav")
            .resizable(false)
            .exact_size(198.0)
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(Color32::TRANSPARENT)
                    .inner_margin(Margin { left: 14, right: 10, top: 0, bottom: 0 }),
            )
            .show(ui, |ui| self.sidebar(ui));

        egui::Panel::bottom("actions")
            .exact_size(64.0)
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(Color32::TRANSPARENT)
                    .inner_margin(Margin { left: 16, right: 20, top: 10, bottom: 10 }),
            )
            .show(ui, |ui| screens::bottom_bar(self, ui));

        egui::CentralPanel::default()
            .frame(
                egui::Frame::new().fill(Color32::TRANSPARENT).inner_margin(Margin {
                    left: 4,
                    right: 18,
                    top: 10,
                    bottom: 4,
                }),
            )
            .show(ui, |ui| match self.screen {
                Screen::Home => screens::home::show(self, ui),
                Screen::Shaders => screens::shaders::show(self, ui),
                Screen::Settings => screens::settings::show(self, ui),
            });

        if self.confirm_clear {
            let mut open = true;
            egui::Window::new("Apagar o cache?")
                .collapsible(false)
                .resizable(false)
                .open(&mut open)
                .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                .show(&ctx, |ui| {
                    ui.label(RichText::new("Os shaders compilados serão perdidos e compilados de novo depois.").size(13.0).color(theme::MUTED));
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if theme::pill(ui, "Apagar", true).clicked() {
                            self.clear_cache();
                        }
                        if theme::pill(ui, "Cancelar", false).clicked() {
                            self.confirm_clear = false;
                        }
                    });
                });
            if !open {
                self.confirm_clear = false;
            }
        }

        if self.confirm_reset {
            let mut open = true;
            egui::Window::new("Restaurar as configurações do jogo?")
                .collapsible(false)
                .resizable(false)
                .open(&mut open)
                .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                .show(&ctx, |ui| {
                    ui.label(
                        RichText::new("As opções do F10 voltam ao padrão do jogo (as texturas de personagens voltam para ultra). Saves e cache não são tocados.")
                            .size(13.0)
                            .color(theme::MUTED),
                    );
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if theme::pill(ui, "Restaurar", true).clicked() {
                            self.reset_game_settings();
                        }
                        if theme::pill(ui, "Cancelar", false).clicked() {
                            self.confirm_reset = false;
                        }
                    });
                });
            if !open {
                self.confirm_reset = false;
            }
        }

        self.toast(&ctx);
    }
}

impl RafxApp {
    fn toast(&mut self, ctx: &egui::Context) {
        let Some(toast) = &self.toast else { return };
        let color = if toast.error { theme::ROSE } else { theme::MINT };
        egui::Area::new(egui::Id::unique("toast"))
            .anchor(Align2::CENTER_BOTTOM, [0.0, -86.0])
            .order(egui::Order::Foreground)
            .interactable(false)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(theme::CARD_TOP)
                    .stroke(Stroke::new(1.0, theme::alpha(color, 110)))
                    .corner_radius(CornerRadius::same(12))
                    .inner_margin(Margin::symmetric(16, 9))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let (rect, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
                            ui.painter().circle_filled(rect.center(), 4.0, color);
                            ui.label(RichText::new(&toast.text).size(12.5).color(theme::TEXT));
                        });
                    });
            });
    }
}

enum WinButton {
    Minimize,
    Maximize,
    Close,
}

fn window_button(ui: &mut egui::Ui, kind: WinButton) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(30.0, 26.0), Sense::click());
    let hover = match kind {
        WinButton::Close => theme::ROSE,
        _ => theme::PURPLE_DEEP,
    };
    if response.hovered() {
        ui.painter().rect_filled(rect, CornerRadius::same(7), theme::alpha(hover, 120));
    }
    let color = if response.hovered() { theme::TEXT } else { theme::MUTED };
    let stroke = Stroke::new(1.4, color);
    let c = rect.center();
    match kind {
        WinButton::Minimize => {
            ui.painter().line_segment([pos2(c.x - 5.0, c.y), pos2(c.x + 5.0, c.y)], stroke);
        }
        WinButton::Maximize => {
            ui.painter().rect_stroke(
                egui::Rect::from_center_size(c, vec2(9.0, 9.0)),
                CornerRadius::same(2),
                stroke,
                egui::StrokeKind::Inside,
            );
        }
        WinButton::Close => {
            ui.painter().line_segment([pos2(c.x - 4.5, c.y - 4.5), pos2(c.x + 4.5, c.y + 4.5)], stroke);
            ui.painter().line_segment([pos2(c.x - 4.5, c.y + 4.5), pos2(c.x + 4.5, c.y - 4.5)], stroke);
        }
    }
    response
}

/// The size of everything under a folder, in bytes.
fn folder_size(root: &Path) -> u64 {
    let mut total = 0;
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            let Ok(file_type) = entry.file_type() else { continue };
            if file_type.is_dir() {
                stack.push(entry.path());
            } else if let Ok(meta) = entry.metadata() {
                total += meta.len();
            }
        }
    }
    total
}

pub fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

/// The line without the terminal colours the runtime writes (ESC [ ... m).
fn strip_ansi(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            if chars.next() == Some('[') {
                for c in chars.by_ref() {
                    if ('@'..='~').contains(&c) {
                        break;
                    }
                }
            }
            continue;
        }
        if c != '\r' {
            out.push(c);
        }
    }
    out
}
