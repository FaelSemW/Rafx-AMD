//! Native GUI Launcher embedded inside `rafx.exe`.
//! Exposes NVIDIA DLSS, AMD FSR 3/4, Frame Gen, 30 FPS pacing, face fix, 1-click SDK downloads,
//! %LOCALAPPDATA%\Rafx cache management, and background full-game/shader precompilation (%).

pub mod beta;
pub mod model;
pub mod theme;
pub mod worker;

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, mpsc};

use beta::{BetaConfig, BetaStatus, beta_home_dir, beta_logs_dir, clear_beta_cache, inspect_beta_status, load_beta_config, save_beta_config};
use model::{HardwareInfo, LauncherConfig, PrecompileState, SdkStatus, Tab, home_dir, inspect_sdks, load_config, save_config};
use theme::{colors, draw_app_icon, draw_gradient_bar, draw_progress_bar, draw_scrollbar, draw_text, fill_rect, fill_round_card, scale, wide};
use worker::{ActiveProcesses, WM_WORKER_EVENT, WorkerEvent, detect_game_exe, launcher_dir, open_folder, pick_game_exe_dialog, probe_hardware, spawn_beta_launch, spawn_beta_nv_profile, spawn_beta_tool, spawn_full_precompile, spawn_rafx_command};

const WINDOW_W: i32 = 1080;
const WINDOW_H: i32 = 780;
const MIN_WINDOW_W: i32 = 900;
const MIN_WINDOW_H: i32 = 640;
const MAX_LOG_LINES: usize = 1200;
const DT_LEFT: u32 = 0x0;
const DT_CENTER: u32 = 0x1;
const DT_RIGHT: u32 = 0x2;
const DT_VCENTER: u32 = 0x4;
const DT_SINGLELINE: u32 = 0x20;
const DT_END_ELLIPSIS: u32 = 0x8000;

#[derive(Clone, Copy, PartialEq, Eq)]
enum DragBar {
    MainScroll,
    LogScroll,
}

#[derive(Clone, PartialEq, Eq)]
enum Action {
    SwitchTab(Tab),
    PickGame,
    AutoDetectGame,
    SetConsole(&'static str),
    SetPreset(&'static str),
    ApplyRecommended,
    SetFps(&'static str),
    SetRes(&'static str),
    SetDlss(&'static str),
    SetDlssPreset(&'static str),
    SetFrameGen(&'static str),
    SetFgType(&'static str),
    ToggleFrameGenReady,
    ToggleFaceFix,
    SetRt(&'static str),
    SetAmbient(&'static str),
    SetTexQuality(&'static str),
    SetSharpen(&'static str),
    ToggleFullscreen,
    SetHdr(&'static str),
    ToggleMnk,
    SetPrompts(&'static str),
    ToggleAutoLaunch,
    StartPrecompile,
    CancelPrecompile,
    LaunchGame { skip_preload: bool },
    DownloadSdk { label: &'static str, cmd: &'static str },
    ClearShaders,
    OpenRafxFolder,
    RefreshStatus,
    BetaAutoDetectGame,
    BetaPickGame,
    BetaSync,
    BetaPreload,
    BetaLaunch,
    BetaLaunchRecommended,
    BetaNvProfile(u32),
    BetaSetConsole(&'static str),
    BetaSetStreamBudget(&'static str),
    BetaSetPipelineWait(&'static str),
    BetaSetTextureDetail(&'static str),
    BetaSetPreloadThreads(&'static str),
    BetaSetFps(&'static str),
    BetaSetDisplay(&'static str),
    BetaSetRes(&'static str),
    BetaSetUpscaler(&'static str),
    BetaSetScale(&'static str),
    BetaSetFrameGen(&'static str),
    BetaSetGenerator(&'static str),
    BetaSetControls(&'static str),
    BetaSetPrompts(&'static str),
    BetaToggleMfg,
    BetaToggleSkipIntro,
    BetaTogglePerfOverlay,
    BetaDownloadSdk { label: &'static str, kind: &'static str },
    BetaOpenFolder,
    BetaOpenLogs,
    BetaClearCache,
    BetaZipLogs,
    LogTop,
    LogBottom,
    ToggleLogFollow,
}

#[derive(Clone)]
struct HitRegion {
    rect: windows_sys::Win32::Foundation::RECT,
    action: Action,
}

struct AppState {
    tab: Tab,
    cfg: LauncherConfig,
    has_saved_settings: bool,
    hw: HardwareInfo,
    sdks: SdkStatus,
    beta_cfg: BetaConfig,
    beta_status: BetaStatus,
    precompile: PrecompileState,
    game_running: bool,
    download_busy: Option<String>,
    status_banner: String,
    logs: VecDeque<String>,
    log_scroll: i32,
    log_max_scroll: i32,
    log_visible_rows: i32,
    log_auto_follow: bool,
    log_rect: windows_sys::Win32::Foundation::RECT,
    log_track_rect: windows_sys::Win32::Foundation::RECT,
    log_thumb_rect: Option<windows_sys::Win32::Foundation::RECT>,
    main_track_rect: windows_sys::Win32::Foundation::RECT,
    main_thumb_rect: Option<windows_sys::Win32::Foundation::RECT>,
    dragging: Option<(DragBar, i32, i32)>,
    suppress_click: bool,
    hits: Vec<HitRegion>,
    hover: Option<usize>,
    scroll_y: i32,
    max_scroll: i32,
    body_span_h: i32,
    procs: Arc<ActiveProcesses>,
    tx: mpsc::Sender<WorkerEvent>,
    rx: mpsc::Receiver<WorkerEvent>,
    hwnd: usize,
}

impl AppState {
    fn new() -> Self {
        rafx_core::renamed::carry_over_with(true);
        let has_saved_settings = model::settings_file().is_file();
        let cfg = load_config();
        let beta_cfg = load_beta_config(cfg.game_exe.as_deref());
        let hw = HardwareInfo::default();
        let dir = launcher_dir();
        let sdks = inspect_sdks(&dir, &hw);
        let beta_status = inspect_beta_status(&dir);
        let (tx, rx) = mpsc::channel();
        let empty = windows_sys::Win32::Foundation::RECT { left: 0, top: 0, right: 0, bottom: 0 };
        Self {
            tab: Tab::Play,
            cfg,
            has_saved_settings,
            hw,
            sdks,
            beta_cfg,
            beta_status,
            precompile: PrecompileState::default(),
            game_running: false,
            download_busy: None,
            status_banner: "Configurações salvas automaticamente em %LOCALAPPDATA%\\Rafx".to_owned(),
            logs: VecDeque::from([
                "Rafx Launcher pronto — Americas | Rafx ♥ (30 FPS Real + Face Fix ON)".to_owned(),
            ]),
            log_scroll: 0,
            log_max_scroll: 0,
            log_visible_rows: 1,
            log_auto_follow: true,
            log_rect: empty,
            log_track_rect: empty,
            log_thumb_rect: None,
            main_track_rect: empty,
            main_thumb_rect: None,
            dragging: None,
            suppress_click: false,
            hits: Vec::new(),
            hover: None,
            scroll_y: 0,
            max_scroll: 0,
            body_span_h: 400,
            procs: Arc::new(ActiveProcesses::default()),
            tx,
            rx,
            hwnd: 0,
        }
    }

    fn push_log(&mut self, line: String) {
        if self.logs.len() >= MAX_LOG_LINES {
            self.logs.pop_front();
            if !self.log_auto_follow && self.log_scroll > 0 {
                self.log_scroll -= 1;
            }
        }
        self.logs.push_back(line);
        if self.log_auto_follow {
            self.log_scroll = i32::MAX;
        }
    }

    fn persist(&mut self) {
        if let Err(e) = save_config(&self.cfg) {
            self.status_banner = format!("Aviso ao salvar configurações: {e}");
        }
    }

    fn persist_beta(&mut self) {
        if let Err(e) = save_beta_config(&self.beta_cfg) {
            self.status_banner = format!("Aviso ao salvar config Beta: {e}");
        }
    }

    fn refresh_sdks(&mut self) {
        let dir = launcher_dir();
        self.sdks = inspect_sdks(&dir, &self.hw);
        self.beta_status = inspect_beta_status(&dir);
    }

    fn handle_event(&mut self, ev: WorkerEvent) {
        match ev {
            WorkerEvent::HardwareReady(hw) => {
                self.hw = hw;
                let mut changed = false;
                if !self.has_saved_settings {
                    let game = self.cfg.game_exe.clone();
                    let auto_launch = self.cfg.auto_launch_after_precompile;
                    self.cfg = LauncherConfig::recommended_for_hw(&self.hw);
                    self.cfg.game_exe = game;
                    self.cfg.auto_launch_after_precompile = auto_launch;
                    self.has_saved_settings = true;
                    changed = true;
                } else if self.cfg.adapt_to_hardware(&self.hw) {
                    changed = true;
                }
                if changed {
                    self.persist();
                    self.status_banner = format!(
                        "Perfil ajustado automaticamente para {} ♥",
                        if self.hw.adapter_name.is_empty() { "sua GPU" } else { &self.hw.adapter_name }
                    );
                }
                self.refresh_sdks();
            }
            WorkerEvent::GameFound(Some(exe)) => {
                if self.cfg.game_exe.is_none() {
                    self.cfg.game_exe = Some(exe.clone());
                    self.persist();
                    self.push_log(format!("Jogo detectado: {}", exe.display()));
                }
                if self.beta_cfg.game_exe.is_none() {
                    self.beta_cfg.game_exe = Some(exe);
                }
            }
            WorkerEvent::GameFound(None) => {}
            WorkerEvent::ImagePrepared => {
                self.precompile.on_image_prepared();
                self.refresh_sdks();
            }
            WorkerEvent::OutputLine(line) => {
                self.precompile.parse_line(&line);
                self.push_log(line);
            }
            WorkerEvent::PrecompileFinished(err) => {
                self.precompile.finish(err.clone());
                self.refresh_sdks();
                if err.is_none() && self.cfg.auto_launch_after_precompile {
                    self.status_banner = "Pré-compilação 100%! Iniciando Americas | Rafx...".to_owned();
                    self.launch_game(true);
                }
            }
            WorkerEvent::DownloadFinished { label, error } => {
                self.download_busy = None;
                self.refresh_sdks();
                let folder = if label.starts_with("Beta") || label.contains("RafxBeta") {
                    "%LOCALAPPDATA%\\RafxBeta"
                } else {
                    "%LOCALAPPDATA%\\Rafx"
                };
                self.status_banner = match error {
                    None => format!("{label} concluído com sucesso em {folder}!"),
                    Some(e) => e,
                };
            }
            WorkerEvent::GameFinished(error) => {
                self.game_running = false;
                self.refresh_sdks();
                self.status_banner = match error {
                    None => "Sessão finalizada — caches e salvamentos seguros em %LOCALAPPDATA%\\Rafx.".to_owned(),
                    Some(e) => e,
                };
            }
        }
    }

    fn start_precompile(&mut self) {
        if self.precompile.active || self.game_running {
            return;
        }
        if self.cfg.game_exe.as_ref().is_none_or(|p| !p.is_file()) {
            self.status_banner = "Selecione game_scarlett_master.exe antes de pré-compilar!".to_owned();
            return;
        }
        self.persist();
        self.tab = Tab::Precompile;
        self.scroll_y = 0;
        self.precompile.start();
        self.push_log("=== Iniciando Pré-compilação Completa (Jogo + Shaders + Pipelines) ===".to_owned());
        spawn_full_precompile(
            self.cfg.clone(),
            self.procs.clone(),
            self.hwnd,
            self.tx.clone(),
        );
    }

    fn launch_game(&mut self, skip_preload: bool) {
        if self.game_running {
            return;
        }
        if self.cfg.game_exe.as_ref().is_none_or(|p| !p.is_file()) {
            self.status_banner = "Selecione game_scarlett_master.exe para abrir o jogo!".to_owned();
            return;
        }
        self.persist();
        self.game_running = true;
        self.status_banner = "Americas | Rafx está rodando em 30 FPS Estável ♥".to_owned();
        let args = self.cfg.build_play_args(skip_preload);
        self.push_log(format!("Iniciando: rafx.exe {}", args.join(" ")));
        spawn_rafx_command(
            "Americas | Rafx".to_owned(),
            args,
            self.hwnd,
            self.tx.clone(),
            true,
        );
    }

    fn start_beta_preload(&mut self) {
        if self.game_running || self.precompile.active || self.download_busy.is_some() {
            return;
        }
        if self.beta_cfg.game_exe.as_ref().is_none_or(|p| !p.is_file()) {
            self.status_banner = "Selecione game_scarlett_master.exe na aba Beta (Instável)!".to_owned();
            return;
        }
        self.persist_beta();
        let label = "Beta Pré-compilação (Preload)".to_owned();
        self.download_busy = Some(label.clone());
        self.status_banner =
            "Pré-compilando shaders/pipelines do RafxBeta (RAFXBETA_PRELOAD=1) em %LOCALAPPDATA%\\RafxBeta\\cache..."
                .to_owned();
        let args = self.beta_cfg.build_run_args();
        let env = self.beta_cfg.build_preload_env();
        self.push_log(format!(
            "=== Pré-compilação Offline RafxBeta (RAFXBETA_PRELOAD=1): rafxbeta.exe {} ===",
            args.join(" ")
        ));
        let is_rtx = self.hw.supports_dlss()
            && !self.hw.adapter_name.is_empty()
            && (self.beta_status.nv_heap_mb.is_some()
                || self.hw.adapter_name.to_ascii_uppercase().contains("NVIDIA")
                || self.hw.adapter_name.to_ascii_uppercase().contains("RTX"));
        spawn_beta_launch(args, env, None, is_rtx, Some(label), self.hwnd, self.tx.clone());
    }

    fn launch_beta_game(&mut self, recommended_community: bool) {
        if self.game_running || self.precompile.active || self.download_busy.is_some() {
            return;
        }
        if self.beta_cfg.game_exe.as_ref().is_none_or(|p| !p.is_file()) {
            self.status_banner = "Selecione game_scarlett_master.exe na aba Beta (Instável)!".to_owned();
            return;
        }
        if recommended_community {
            self.beta_cfg.console = "series-s".to_owned();
            self.beta_cfg.stream_budget = "2500".to_owned();
        }
        self.persist_beta();
        self.game_running = true;
        let auto_nv_heap_mb = if matches!(self.beta_status.nv_heap_mb, Some(None) | Some(Some(0..=1023)))
        {
            Some(if self.hw.is_eight_gb() { 1024 } else { 2048 })
        } else {
            None
        };
        let is_rtx = self.hw.supports_dlss()
            && !self.hw.adapter_name.is_empty()
            && (self.beta_status.nv_heap_mb.is_some()
                || self.hw.adapter_name.to_ascii_uppercase().contains("NVIDIA")
                || self.hw.adapter_name.to_ascii_uppercase().contains("RTX"));
        self.status_banner = if recommended_community {
            "RafxBeta (Series S + Stream 2500 Limpo) rodando — %LOCALAPPDATA%\\RafxBeta".to_owned()
        } else {
            "RafxBeta (Modo Original v1.1.6 Limpo) rodando — %LOCALAPPDATA%\\RafxBeta".to_owned()
        };
        let args = self.beta_cfg.build_run_args();
        let env = self.beta_cfg.build_env();
        self.push_log(format!(
            "=== Iniciando Beta Limpo (estilo launch.ps1): rafxbeta.exe {} [Home: {}] ===",
            args.join(" "),
            beta_home_dir().display(),
        ));
        spawn_beta_launch(
            args,
            env,
            auto_nv_heap_mb,
            is_rtx,
            None,
            self.hwnd,
            self.tx.clone(),
        );
    }

    fn trigger_action(&mut self, action: Action) {
        match action {
            Action::SwitchTab(tab) => {
                self.tab = tab;
                self.scroll_y = 0;
                if tab == Tab::Beta && beta::has_embedded_beta() {
                    if let Err(e) = beta::sync_beta_runtime(&launcher_dir()) {
                        self.push_log(format!("Aviso ao extrair RafxBeta embutido: {e}"));
                    }
                }
                self.refresh_sdks();
            }
            Action::PickGame => {
                if let Some(p) = pick_game_exe_dialog(self.cfg.game_exe.as_deref()) {
                    self.cfg.game_exe = Some(p.clone());
                    self.persist();
                    self.status_banner = format!("Jogo selecionado: {}", p.display());
                }
            }
            Action::AutoDetectGame => {
                if let Some(p) = detect_game_exe() {
                    self.cfg.game_exe = Some(p.clone());
                    self.persist();
                    self.status_banner = format!("Encontrado: {}", p.display());
                } else {
                    self.status_banner = "game_scarlett_master.exe não encontrado automaticamente. Clique em Procurar Jogo.".to_owned();
                }
            }
            Action::SetConsole(v) => {
                self.cfg.preset = "custom".to_owned();
                self.cfg.console = v.to_owned();
                self.cfg.adapt_to_hardware(&self.hw);
                self.persist();
            }
            Action::ApplyRecommended => {
                let game = self.cfg.game_exe.clone();
                let fullscreen = self.cfg.fullscreen;
                let mnk = self.cfg.mnk;
                let prompts = self.cfg.prompts.clone();
                let hdr = self.cfg.hdr.clone();
                let auto_launch = self.cfg.auto_launch_after_precompile;
                self.cfg = LauncherConfig::recommended_for_hw(&self.hw);
                self.cfg.game_exe = game;
                self.cfg.fullscreen = fullscreen;
                self.cfg.mnk = mnk;
                self.cfg.prompts = prompts;
                self.cfg.hdr = hdr;
                self.cfg.auto_launch_after_precompile = auto_launch;
                self.persist();
                self.status_banner = format!("Configuração recomendada aplicada para {} ♥", self.hw.adapter_name);
            }
            Action::SetPreset(v) => {
                self.cfg.apply_preset_for_hw(v, &self.hw);
                self.persist();
                self.status_banner = match v {
                    "lite" => "Modo Leve / 6 GB aplicado — prioriza estabilidade e FPS ♥".to_owned(),
                    "medium" => "Modo Equilibrado aplicado — boa imagem e desempenho para sua GPU ♥".to_owned(),
                    "high" => "Modo Qualidade aplicado respeitando os limites da sua GPU ♥".to_owned(),
                    "ultra" => "Modo Ultra Perf aplicado — uso mínimo de VRAM".to_owned(),
                    _ => "Perfil Personalizado ativo ♥".to_owned(),
                };
            }
            Action::SetFps(v) => { self.cfg.preset = "custom".to_owned(); self.cfg.fps = v.to_owned(); self.persist(); }
            Action::SetRes(v) => { self.cfg.preset = "custom".to_owned(); self.cfg.res = v.to_owned(); self.persist(); }
            Action::SetDlss(v) => {
                self.cfg.preset = "custom".to_owned();
                self.cfg.dlss = v.to_owned();
                self.cfg.adapt_to_hardware(&self.hw);
                self.persist();
            }
            Action::SetDlssPreset(v) => {
                self.cfg.preset = "custom".to_owned();
                self.cfg.dlss_preset = v.to_owned();
                self.cfg.adapt_to_hardware(&self.hw);
                self.persist();
            }
            Action::SetFrameGen(v) => {
                self.cfg.preset = "custom".to_owned();
                self.cfg.framegen = v.to_owned();
                self.cfg.adapt_to_hardware(&self.hw);
                self.persist();
            }
            Action::SetFgType(v) => {
                self.cfg.preset = "custom".to_owned();
                self.cfg.fg_type = v.to_owned();
                self.cfg.adapt_to_hardware(&self.hw);
                self.persist();
            }
            Action::ToggleFrameGenReady => {
                self.cfg.preset = "custom".to_owned();
                self.cfg.framegen_ready = !self.cfg.framegen_ready;
                self.cfg.adapt_to_hardware(&self.hw);
                self.persist();
            }
            Action::ToggleFaceFix => { self.cfg.preset = "custom".to_owned(); self.cfg.face_fix = !self.cfg.face_fix; self.persist(); }
            Action::SetRt(v) => {
                self.cfg.preset = "custom".to_owned();
                self.cfg.rt = v.to_owned();
                self.cfg.adapt_to_hardware(&self.hw);
                self.persist();
            }
            Action::SetAmbient(v) => { self.cfg.preset = "custom".to_owned(); self.cfg.ambient = v.to_owned(); self.persist(); }
            Action::SetTexQuality(v) => { self.cfg.preset = "custom".to_owned(); self.cfg.texture_quality = v.to_owned(); self.persist(); }
            Action::SetSharpen(v) => { self.cfg.preset = "custom".to_owned(); self.cfg.sharpen = v.to_owned(); self.persist(); }
            Action::ToggleFullscreen => { self.cfg.fullscreen = !self.cfg.fullscreen; self.persist(); }
            Action::SetHdr(v) => { self.cfg.hdr = v.to_owned(); self.persist(); }
            Action::ToggleMnk => { self.cfg.mnk = !self.cfg.mnk; self.persist(); }
            Action::SetPrompts(v) => { self.cfg.prompts = v.to_owned(); self.persist(); }
            Action::ToggleAutoLaunch => { self.cfg.auto_launch_after_precompile = !self.cfg.auto_launch_after_precompile; self.persist(); }
            Action::StartPrecompile => self.start_precompile(),
            Action::CancelPrecompile => {
                self.procs.kill_precompile();
                self.status_banner = "Cancelando pré-compilação (cache feito até aqui é mantido)...".to_owned();
            }
            Action::LaunchGame { skip_preload } => self.launch_game(skip_preload),
            Action::DownloadSdk { label, cmd } => {
                if self.download_busy.is_some() {
                    return;
                }
                self.download_busy = Some(label.to_owned());
                self.status_banner = format!("Baixando {label}...");
                self.push_log(format!("=== Baixando {label} (`rafx.exe {cmd}`) ==="));
                spawn_rafx_command(
                    label.to_owned(),
                    vec![cmd.to_owned()],
                    self.hwnd,
                    self.tx.clone(),
                    false,
                );
            }
            Action::ClearShaders => {
                if self.precompile.active || self.game_running || self.download_busy.is_some() {
                    return;
                }
                self.download_busy = Some("Limpeza de cache".to_owned());
                self.status_banner = "Limpando shaders e pipelines de %LOCALAPPDATA%\\Rafx...".to_owned();
                spawn_rafx_command(
                    "Limpeza de cache".to_owned(),
                    vec!["clear-shaders".to_owned()],
                    self.hwnd,
                    self.tx.clone(),
                    false,
                );
            }
            Action::OpenRafxFolder => open_folder(&home_dir()),
            Action::RefreshStatus => {
                self.refresh_sdks();
                self.status_banner = "Status dos SDKs e caches Rafx / RafxBeta atualizado!".to_owned();
            }
            Action::BetaAutoDetectGame => {
                if let Some(p) = detect_game_exe() {
                    self.beta_cfg.game_exe = Some(p.clone());
                    self.persist_beta();
                    self.status_banner = format!("Beta: encontrado {}", p.display());
                } else {
                    self.status_banner = "Beta: game_scarlett_master.exe não encontrado automaticamente.".to_owned();
                }
            }
            Action::BetaPickGame => {
                if let Some(p) = pick_game_exe_dialog(self.beta_cfg.game_exe.as_deref()) {
                    self.beta_cfg.game_exe = Some(p.clone());
                    self.persist_beta();
                    self.status_banner = format!("Beta: jogo selecionado {}", p.display());
                }
            }
            Action::BetaSync => {
                if self.download_busy.is_some() || self.game_running {
                    return;
                }
                self.download_busy = Some("Sincronização RafxBeta".to_owned());
                self.status_banner = "Sincronizando binários RafxBeta para %LOCALAPPDATA%\\RafxBeta\\bin...".to_owned();
                self.push_log("=== Sincronizando RafxBeta (rafxbeta.exe + shader-replace) em %LOCALAPPDATA%\\RafxBeta\\bin ===".to_owned());
                spawn_rafx_command(
                    "Sincronização RafxBeta".to_owned(),
                    vec!["beta-sdk".to_owned(), "sync".to_owned()],
                    self.hwnd,
                    self.tx.clone(),
                    false,
                );
            }
            Action::BetaPreload => self.start_beta_preload(),
            Action::BetaLaunch => self.launch_beta_game(false),
            Action::BetaLaunchRecommended => self.launch_beta_game(true),
            Action::BetaNvProfile(mb) => {
                if self.download_busy.is_some() || self.game_running {
                    return;
                }
                let label = format!("Beta NVIDIA Shader Heap ({mb} MB)");
                self.download_busy = Some(label.clone());
                self.status_banner = format!("Aplicando perfil NVIDIA nv-profile --mb {mb} (confirme o prompt Admin UAC)...");
                self.push_log(format!("=== Aplicando `rafxbeta.exe nv-profile --mb {mb}` (perfil NVIDIA RafxBeta) ==="));
                spawn_beta_nv_profile(mb, self.hwnd, self.tx.clone());
            }
            Action::BetaSetConsole(v) => { self.beta_cfg.console = v.to_owned(); self.persist_beta(); }
            Action::BetaSetStreamBudget(v) => { self.beta_cfg.stream_budget = v.to_owned(); self.persist_beta(); }
            Action::BetaSetPipelineWait(v) => { self.beta_cfg.pipeline_wait_ms = v.to_owned(); self.persist_beta(); }
            Action::BetaSetTextureDetail(v) => { self.beta_cfg.texture_detail = v.to_owned(); self.persist_beta(); }
            Action::BetaSetPreloadThreads(v) => { self.beta_cfg.preload_threads = v.to_owned(); self.persist_beta(); }
            Action::BetaSetFps(v) => { self.beta_cfg.fps = v.to_owned(); self.persist_beta(); }
            Action::BetaSetDisplay(v) => { self.beta_cfg.display_mode = v.to_owned(); self.persist_beta(); }
            Action::BetaSetRes(v) => { self.beta_cfg.resolution = v.to_owned(); self.persist_beta(); }
            Action::BetaSetUpscaler(v) => { self.beta_cfg.upscaler = v.to_owned(); self.persist_beta(); }
            Action::BetaSetScale(v) => { self.beta_cfg.upscaler_scale = v.to_owned(); self.persist_beta(); }
            Action::BetaSetFrameGen(v) => { self.beta_cfg.framegen = v.to_owned(); self.persist_beta(); }
            Action::BetaSetGenerator(v) => { self.beta_cfg.frame_generator = v.to_owned(); self.persist_beta(); }
            Action::BetaSetControls(v) => { self.beta_cfg.controls = v.to_owned(); self.persist_beta(); }
            Action::BetaSetPrompts(v) => { self.beta_cfg.prompts = v.to_owned(); self.persist_beta(); }
            Action::BetaToggleMfg => { self.beta_cfg.mfg_unlocker = !self.beta_cfg.mfg_unlocker; self.persist_beta(); }
            Action::BetaToggleSkipIntro => { self.beta_cfg.skip_intro = !self.beta_cfg.skip_intro; self.persist_beta(); }
            Action::BetaTogglePerfOverlay => { self.beta_cfg.perf_overlay = !self.beta_cfg.perf_overlay; self.persist_beta(); }
            Action::BetaDownloadSdk { label, kind } => {
                if self.download_busy.is_some() || self.game_running {
                    return;
                }
                self.download_busy = Some(label.to_owned());
                self.status_banner = format!("Baixando {label} em %LOCALAPPDATA%\\RafxBeta...");
                self.push_log(format!("=== Baixando {label} (isolado em %LOCALAPPDATA%\\RafxBeta) ==="));
                spawn_rafx_command(
                    label.to_owned(),
                    vec!["beta-sdk".to_owned(), kind.to_owned()],
                    self.hwnd,
                    self.tx.clone(),
                    false,
                );
            }
            Action::BetaOpenFolder => {
                let dir = beta_home_dir();
                let _ = std::fs::create_dir_all(&dir);
                open_folder(&dir);
            }
            Action::BetaOpenLogs => {
                let dir = beta_logs_dir();
                let _ = std::fs::create_dir_all(&dir);
                open_folder(&dir);
            }
            Action::BetaClearCache => {
                if self.game_running || self.download_busy.is_some() {
                    return;
                }
                match clear_beta_cache() {
                    Ok(()) => {
                        self.refresh_sdks();
                        self.status_banner = "Cache do RafxBeta limpo (saves preservados)!".to_owned();
                        self.push_log("Cache e temporários removidos de %LOCALAPPDATA%\\RafxBeta\\cache.".to_owned());
                    }
                    Err(e) => {
                        self.status_banner = format!("Erro ao limpar cache Beta: {e}");
                    }
                }
            }
            Action::BetaZipLogs => {
                if self.download_busy.is_some() || self.game_running {
                    return;
                }
                self.download_busy = Some("Beta Zip Logs".to_owned());
                self.status_banner = "Empacotando logs do RafxBeta em %LOCALAPPDATA%\\RafxBeta\\logs...".to_owned();
                self.push_log("=== Empacotando logs isolados do RafxBeta (`rafxbeta.exe zip-logs`) ===".to_owned());
                spawn_beta_tool(
                    "Beta Zip Logs".to_owned(),
                    vec!["zip-logs".to_owned()],
                    self.beta_cfg.build_env(),
                    self.hwnd,
                    self.tx.clone(),
                );
            }
            Action::LogTop => {
                self.log_auto_follow = false;
                self.log_scroll = 0;
            }
            Action::LogBottom => {
                self.log_auto_follow = true;
                self.log_scroll = self.log_max_scroll;
            }
            Action::ToggleLogFollow => {
                self.log_auto_follow = !self.log_auto_follow;
                if self.log_auto_follow {
                    self.log_scroll = self.log_max_scroll;
                }
            }
        }
    }
}

static STATE: Mutex<Option<AppState>> = Mutex::new(None);

fn lock_state() -> std::sync::MutexGuard<'static, Option<AppState>> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

#[cfg(windows)]
mod ui {
    #[path = "../beta_tab.rs"]
    mod beta_tab;
    use super::*;
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::{
        BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject,
        EndPaint, IntersectClipRect, InvalidateRect, PAINTSTRUCT, RestoreDC, SRCCOPY, SaveDC,
        ScreenToClient, SelectClipRgn, SelectObject,
    };
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::HiDpi::{
        DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForWindow, SetProcessDpiAwarenessContext,
    };
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CS_HREDRAW, CS_VREDRAW, CreateWindowExW, DefWindowProcW, DispatchMessageW, GetClientRect,
        GetMessageW, GetSystemMetrics, IDC_ARROW, LoadCursorW, LoadIconW, MINMAXINFO, MSG,
        PostQuitMessage, RegisterClassExW, SM_CXSCREEN, SM_CYSCREEN, SW_SHOW, SetForegroundWindow,
        ShowWindow, TranslateMessage, WM_CLOSE, WM_DESTROY, WM_ERASEBKGND, WM_GETMINMAXINFO,
        WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_PAINT, WM_SIZE, WNDCLASSEXW,
        WS_OVERLAPPEDWINDOW,
    };

    fn dpi_of(hwnd: HWND) -> i32 {
        // SAFETY: queries current window DPI cleanly.
        (unsafe { GetDpiForWindow(hwnd) } as i32).max(96)
    }

    fn rect_contains(r: RECT, p: POINT) -> bool {
        p.x >= r.left && p.x < r.right && p.y >= r.top && p.y < r.bottom
    }

    #[derive(Clone, Copy)]
    enum BtnStyle {
        Normal,
        Active,
        Primary,
    }

    fn draw_button(
        dc: windows_sys::Win32::Graphics::Gdi::HDC,
        st: &mut AppState,
        r: RECT,
        label: &str,
        action: Action,
        style: BtnStyle,
        dpi: i32,
    ) {
        let idx = st.hits.len();
        let hovered = st.hover == Some(idx);
        st.hits.push(HitRegion { rect: r, action });

        let (bg, border, text_col, bold) = match style {
            BtnStyle::Primary => (
                if hovered { colors::PINK_HOT } else { colors::PINK },
                colors::PINK_HOT,
                colors::INK,
                true,
            ),
            BtnStyle::Active => (
                if hovered { colors::BORDER_GLOW } else { colors::CHIP_ACTIVE },
                colors::LILAC,
                colors::TEXT,
                true,
            ),
            BtnStyle::Normal => (
                if hovered { colors::CHIP_HOVER } else { colors::CHIP },
                if hovered { colors::LILAC } else { colors::BORDER },
                colors::LABEL,
                false,
            ),
        };

        fill_round_card(dc, r, scale(10, dpi), bg, border, 1);
        draw_text(
            dc,
            label,
            r,
            13,
            if bold { 600 } else { 500 },
            text_col,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
            dpi,
            false,
        );
    }

    fn btn_style(active: bool, primary: bool) -> BtnStyle {
        if primary {
            BtnStyle::Primary
        } else if active {
            BtnStyle::Active
        } else {
            BtnStyle::Normal
        }
    }

    fn layout_chips_row(
        dc: windows_sys::Win32::Graphics::Gdi::HDC,
        mut st: Option<&mut AppState>,
        bounds: [i32; 3],
        title: &str,
        items: &[(&str, Action, bool)],
        dpi: i32,
    ) -> i32 {
        let [x, y, w] = bounds;
        let s = |v| scale(v, dpi);
        if st.is_some() {
            draw_text(
                dc,
                title,
                RECT { left: x, top: y, right: x + w, bottom: y + s(20) },
                12,
                600,
                colors::LABEL,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
                dpi,
                false,
            );
        }
        let mut cx = x;
        let mut cy = y + s(24);
        let h = s(28);
        let gap = s(6);
        for (label, action, active) in items {
            let chip_w = (s(24) + s((label.chars().count() as i32) * 7)).clamp(s(58), w);
            if cx + chip_w > x + w && cx > x {
                cx = x;
                cy += h + gap;
            }
            if let Some(state) = st.as_deref_mut() {
                let r = RECT { left: cx, top: cy, right: cx + chip_w, bottom: cy + h };
                draw_button(dc, state, r, label, action.clone(), btn_style(*active, false), dpi);
            }
            cx += chip_w + gap;
        }
        cy + h + s(12)
    }

    fn draw_chips_row(
        dc: windows_sys::Win32::Graphics::Gdi::HDC,
        st: &mut AppState,
        bounds: [i32; 3],
        title: &str,
        items: &[(&str, Action, bool)],
        dpi: i32,
    ) -> i32 {
        layout_chips_row(dc, Some(st), bounds, title, items, dpi)
    }

    fn measure_chips_rows(w: i32, rows: &[&[(&str, Action, bool)]], dpi: i32) -> i32 {
        let dummy = std::ptr::null_mut();
        let mut y = scale(42, dpi);
        for items in rows {
            y = layout_chips_row(dummy, None, [0, y, w], "", items, dpi);
        }
        y + scale(8, dpi)
    }

    fn paint_log_card(
        dc: windows_sys::Win32::Graphics::Gdi::HDC,
        st: &mut AppState,
        r: RECT,
        title: &str,
        accent: u32,
        dpi: i32,
    ) {
        let s = |v| scale(v, dpi);
        st.log_rect = r;
        fill_round_card(dc, r, s(12), colors::CARD_ALT, colors::BORDER, 1);

        let follow_lbl = if st.log_auto_follow { "[x] Seguir" } else { "[ ] Seguir" };
        let ctrl_right = r.right - s(12);
        let follow_r = RECT { left: ctrl_right - s(92), top: r.top + s(6), right: ctrl_right, bottom: r.top + s(28) };
        let bot_r = RECT { left: follow_r.left - s(56), top: r.top + s(6), right: follow_r.left - s(6), bottom: r.top + s(28) };
        let top_r = RECT { left: bot_r.left - s(58), top: r.top + s(6), right: bot_r.left - s(6), bottom: r.top + s(28) };
        draw_button(dc, st, top_r, "Topo", Action::LogTop, BtnStyle::Normal, dpi);
        draw_button(dc, st, bot_r, "Fim", Action::LogBottom, BtnStyle::Normal, dpi);
        draw_button(dc, st, follow_r, follow_lbl, Action::ToggleLogFollow, btn_style(st.log_auto_follow, false), dpi);

        draw_text(
            dc,
            title,
            RECT { left: r.left + s(14), top: r.top + s(6), right: top_r.left - s(10), bottom: r.top + s(28) },
            12,
            600,
            accent,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
            dpi,
            false,
        );

        let top = r.top + s(34);
        let bot = (r.bottom - s(10)).max(top + s(24));
        let line_h = s(18);
        let visible_rows = ((bot - top) / line_h).max(1);
        let total = st.logs.len() as i32;
        let max_scroll = (total - visible_rows).max(0);
        st.log_visible_rows = visible_rows;
        st.log_max_scroll = max_scroll;
        if st.log_auto_follow {
            st.log_scroll = max_scroll;
        } else {
            st.log_scroll = st.log_scroll.clamp(0, max_scroll);
        }

        let sb_pad = if max_scroll > 0 { s(28) } else { s(14) };
        st.log_track_rect = RECT { left: r.right - s(20), top, right: r.right - s(8), bottom: bot };
        st.log_thumb_rect = draw_scrollbar(dc, st.log_track_rect, st.log_scroll, max_scroll, visible_rows, dpi);

        // SAFETY: Saves active GDI clip state, clips log viewport strictly, and restores afterward.
        let saved = unsafe { SaveDC(dc) };
        // SAFETY: Restricts line rendering cleanly inside the visible log box.
        unsafe { IntersectClipRect(dc, r.left + s(10), top, (r.right - sb_pad).max(r.left + s(40)), bot) };
        let mut ly = top;
        for line in st.logs.iter().skip(st.log_scroll as usize).take(visible_rows as usize) {
            draw_text(
                dc,
                line,
                RECT { left: r.left + s(14), top: ly, right: r.right - sb_pad, bottom: ly + line_h },
                11,
                400,
                colors::LABEL,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
                dpi,
                true,
            );
            ly += line_h;
        }
        // SAFETY: Pops inner log viewport clip back to caller's clip region.
        unsafe { RestoreDC(dc, saved) };
    }

    fn paint(dc: windows_sys::Win32::Graphics::Gdi::HDC, client: RECT, st: &mut AppState, dpi: i32) {
        let s = |v| scale(v, dpi);
        let empty = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        st.hits.clear();
        st.log_rect = empty;
        st.log_track_rect = empty;
        st.log_thumb_rect = None;
        st.main_track_rect = empty;
        st.main_thumb_rect = None;

        fill_rect(dc, client, colors::BG);
        draw_gradient_bar(dc, 0, 0, client.right, s(4));

        // Top Header Card with Neon Kuromi icon
        let advice = st.hw.advice();
        let header_h = if advice.is_some() { s(114) } else { s(98) };
        fill_rect(dc, RECT { left: 0, top: s(4), right: client.right, bottom: header_h }, colors::HEADER);
        fill_rect(dc, RECT { left: 0, top: header_h - 1, right: client.right, bottom: header_h }, colors::BORDER);

        draw_app_icon(dc, s(20), s(13), s(36));
        draw_text(
            dc,
            "Rafx Launcher",
            RECT { left: s(64), top: s(12), right: s(232), bottom: s(42) },
            22,
            700,
            colors::TEXT,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            dpi,
            false,
        );
        draw_text(
            dc,
            "Americas · Xbox Series X|S",
            RECT { left: s(238), top: s(15), right: client.right - s(20), bottom: s(40) },
            11,
            600,
            colors::PINK,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
            dpi,
            false,
        );
        draw_text(
            dc,
            &st.hw.summary(),
            RECT { left: s(64), top: s(42), right: client.right - s(20), bottom: s(59) },
            11,
            400,
            colors::LILAC,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
            dpi,
            false,
        );
        if let Some(tip) = &advice {
            draw_text(
                dc,
                tip,
                RECT { left: s(64), top: s(59), right: client.right - s(20), bottom: s(76) },
                11,
                600,
                colors::AMBER,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
                dpi,
                false,
            );
        }

        // Navigation Tabs cleanly spaced
        let tabs = [
            ("1. Jogar & Config", Tab::Play, s(154)),
            ("2. Pré-compilar (%)", Tab::Precompile, s(164)),
            ("3. Downloads & Pasta", Tab::Downloads, s(176)),
            ("4. Beta (Instável)", Tab::Beta, s(168)),
        ];
        let mut tx = s(20);
        let tab_y = header_h - s(31);
        let tab_h = s(24);
        for (label, tab, tw) in tabs {
            let r = RECT { left: tx, top: tab_y, right: tx + tw, bottom: tab_y + tab_h };
            draw_button(dc, st, r, label, Action::SwitchTab(tab), btn_style(st.tab == tab, false), dpi);
            tx += tw + s(8);
        }

        // Scrollable Body Area
        let footer_h = s(64);
        let body_top = header_h + s(10);
        let body_bot = (client.bottom - footer_h).max(body_top + s(100));
        st.body_span_h = (body_bot - body_top).max(1);
        // SAFETY: clipping body region inside DC.
        unsafe { IntersectClipRect(dc, 0, body_top, client.right, body_bot) };

        match st.tab {
            Tab::Play => paint_play_tab(dc, client, st, body_top, body_bot, dpi),
            Tab::Precompile => paint_precompile_tab(dc, client, st, body_top, body_bot, dpi),
            Tab::Downloads => paint_downloads_tab(dc, client, st, body_top, body_bot, dpi),
            Tab::Beta => beta_tab::paint_beta_tab(dc, client, st, body_top, body_bot, dpi),
        }

        // Restore clip before painting main scrollbar and sticky footer bar.
        // SAFETY: resets active GDI clipping region to full memory DC.
        unsafe { SelectClipRgn(dc, std::ptr::null_mut()) };
        if st.max_scroll > 0 {
            st.scroll_y = st.scroll_y.clamp(0, st.max_scroll);
            st.main_track_rect = RECT {
                left: client.right - s(16),
                top: body_top + s(2),
                right: client.right - s(4),
                bottom: body_bot - s(2),
            };
            st.main_thumb_rect = draw_scrollbar(dc, st.main_track_rect, st.scroll_y, st.max_scroll, st.body_span_h, dpi);
        } else {
            st.scroll_y = 0;
        }

        let fy = client.bottom - footer_h;
        fill_rect(dc, RECT { left: 0, top: fy, right: client.right, bottom: client.bottom }, colors::HEADER);
        fill_rect(dc, RECT { left: 0, top: fy, right: client.right, bottom: fy + 1 }, colors::BORDER);

        draw_text(
            dc,
            &st.status_banner,
            RECT { left: s(20), top: fy + s(12), right: client.right - s(464), bottom: client.bottom - s(10) },
            12,
            400,
            colors::AMBER,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
            dpi,
            false,
        );

        let pre_btn = RECT {
            left: client.right - s(450),
            top: fy + s(14),
            right: client.right - s(266),
            bottom: fy + s(50),
        };
        if st.tab == Tab::Beta {
            draw_button(
                dc,
                st,
                pre_btn,
                if st.download_busy.as_deref() == Some("Beta Pré-compilação (Preload)") {
                    "Pré-compilando Beta..."
                } else {
                    "Pré-compilar Beta"
                },
                Action::BetaPreload,
                BtnStyle::Normal,
                dpi,
            );
        } else {
            draw_button(
                dc,
                st,
                pre_btn,
                if st.precompile.active { "Vendo Progresso (%)" } else { "Pré-compilar Tudo (%)" },
                if st.precompile.active { Action::SwitchTab(Tab::Precompile) } else { Action::StartPrecompile },
                BtnStyle::Normal,
                dpi,
            );
        }

        let play_btn = RECT {
            left: client.right - s(254),
            top: fy + s(12),
            right: client.right - s(20),
            bottom: fy + s(52),
        };
        if st.tab == Tab::Beta {
            draw_button(
                dc,
                st,
                play_btn,
                if st.game_running { "Beta em Execução ♥" } else { "Jogar Beta (v1.1.6)" },
                Action::BetaLaunch,
                BtnStyle::Primary,
                dpi,
            );
        } else {
            draw_button(
                dc,
                st,
                play_btn,
                if st.game_running { "Jogo em Execução ♥" } else { "Abrir Americas | Rafx" },
                Action::LaunchGame { skip_preload: st.precompile.finished },
                BtnStyle::Primary,
                dpi,
            );
        }
    }

    fn paint_play_tab(
        dc: windows_sys::Win32::Graphics::Gdi::HDC,
        client: RECT,
        st: &mut AppState,
        body_top: i32,
        body_bot: i32,
        dpi: i32,
    ) {
        let s = |v| scale(v, dpi);
        let pad_l = s(20);
        let pad_r = s(26);
        let full_w = (client.right - pad_l - pad_r).max(s(440));
        let mut y = body_top - st.scroll_y;

        // Game Path Card
        let game_h = s(76);
        fill_round_card(
            dc,
            RECT { left: pad_l, top: y, right: pad_l + full_w, bottom: y + game_h },
            scale(12, dpi),
            colors::CARD,
            colors::BORDER,
            1,
        );
        draw_text(
            dc,
            "Pasta / Executável do Jogo (game_scarlett_master.exe)",
            RECT { left: pad_l + s(14), top: y + s(10), right: pad_l + full_w - s(296), bottom: y + s(30) },
            13,
            600,
            colors::PINK,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
            dpi,
            false,
        );
        let path_str = st.cfg.game_exe.as_ref().map_or_else(
            || "Nenhum jogo selecionado — clique em Procurar Jogo...".to_owned(),
            |p| p.to_string_lossy().into_owned(),
        );
        draw_text(
            dc,
            &path_str,
            RECT { left: pad_l + s(14), top: y + s(36), right: pad_l + full_w - s(296), bottom: y + s(62) },
            12,
            400,
            colors::TEXT,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
            dpi,
            true,
        );
        draw_button(
            dc,
            st,
            RECT { left: pad_l + full_w - s(282), top: y + s(20), right: pad_l + full_w - s(150), bottom: y + s(54) },
            "Auto-Detectar",
            Action::AutoDetectGame,
            BtnStyle::Normal,
            dpi,
        );
        draw_button(
            dc,
            st,
            RECT { left: pad_l + full_w - s(142), top: y + s(20), right: pad_l + full_w - s(12), bottom: y + s(54) },
            "Procurar Jogo...",
            Action::PickGame,
            BtnStyle::Normal,
            dpi,
        );
        y += game_h + s(12);

        let col_gap = s(14);
        let col_w = (full_w - col_gap) / 2;
        let lx = pad_l;
        let rx = pad_l + col_w + col_gap;
        let lw = col_w - s(28);
        let rw = col_w - s(28);

        let has_dlss = st.hw.supports_dlss();
        let has_fg_native = st.hw.supports_dlss_fg();
        let has_2030 = st.hw.supports_rtx_20_30_fg();
        let has_rt_hw = st.hw.supports_hw_rt();
        let has_blackwell = st.hw.supports_blackwell_mfg();

        let console = st.cfg.console.clone();
        let console_items = [
            ("Auto GPU", Action::SetConsole("auto"), console == "auto"),
            ("Series S (Leve)", Action::SetConsole("series-s"), console == "series-s"),
            ("Series X (Completo)", Action::SetConsole("series-x"), console == "series-x"),
        ];
        let preset = st.cfg.preset.clone();
        let preset_items = [
            ("Auto (Sua GPU)", Action::ApplyRecommended, false),
            ("Leve (FPS / 6GB)", Action::SetPreset("lite"), preset == "lite"),
            ("Equilibrado", Action::SetPreset("medium"), preset == "medium"),
            ("Qualidade", Action::SetPreset("high"), preset == "high"),
        ];
        let preset_title = if preset == "custom" {
            "Modo Rápido (Personalizado ativo)"
        } else {
            "Modo Rápido (Predefinições)"
        };
        let fps = st.cfg.fps.clone();
        let fps_items = [
            ("30 FPS Real", Action::SetFps("30"), fps == "30"),
            ("45 FPS", Action::SetFps("45"), fps == "45"),
            ("60 FPS", Action::SetFps("60"), fps == "60"),
            ("120 FPS", Action::SetFps("120"), fps == "120"),
            ("Livre", Action::SetFps("1000"), fps == "1000"),
        ];

        let dlss = st.cfg.dlss.clone();
        let effective_series_s = console == "series-s" || (console == "auto" && st.hw.is_eight_gb());
        let res = st.cfg.res.clone();
        let res_items: Vec<(&'static str, Action, bool)> = if effective_series_s && (!has_dlss || dlss == "off") {
            vec![("1080p Nativo (Series S)", Action::SetRes("1080to1440"), true)]
        } else if effective_series_s {
            vec![
                ("1080p Nativo (Series S)", Action::SetRes("1080to1440"), res == "1080to1440"),
                ("1440p", Action::SetRes("1440"), res == "1440"),
                ("4K (2160p)", Action::SetRes("4k"), res == "4k"),
            ]
        } else {
            vec![
                ("1080p->1440p", Action::SetRes("1080to1440"), res == "1080to1440"),
                ("1440p Nativo", Action::SetRes("1440"), res == "1440"),
                ("4K (2160p)", Action::SetRes("4k"), res == "4k"),
            ]
        };

        let face_fix = st.cfg.face_fix;
        let face_items = [
            ("Face Fix ATIVO", Action::ToggleFaceFix, face_fix),
            ("Ignorar (Rápido)", Action::ToggleFaceFix, !face_fix),
        ];
        let full = st.cfg.fullscreen;
        let mnk = st.cfg.mnk;
        let hdr = st.cfg.hdr.clone();
        let prompts = st.cfg.prompts.clone();
        let screen_items = [
            ("Tela Cheia", Action::ToggleFullscreen, full),
            ("Teclado/Mouse", Action::ToggleMnk, mnk),
            ("HDR Auto", Action::SetHdr(""), hdr.is_empty()),
            ("HDR On", Action::SetHdr("1"), hdr == "1"),
            ("Botão PS", Action::SetPrompts("ps"), prompts == "ps"),
            ("Xbox", Action::SetPrompts("xbox"), prompts == "xbox"),
        ];

        let dlss_items: Vec<(&'static str, Action, bool)> = if !has_dlss {
            vec![("Nativo do Jogo (GPU sem DLSS)", Action::SetDlss("off"), true)]
        } else if effective_series_s {
            vec![
                ("Off", Action::SetDlss("off"), dlss == "off"),
                ("Quality (720p)", Action::SetDlss("quality"), dlss == "quality" || dlss == "dlaa"),
                ("Balanced (626p)", Action::SetDlss("balanced"), dlss == "balanced"),
                ("Performance (540p)", Action::SetDlss("performance"), dlss == "performance"),
                ("Ultra Perf (360p)", Action::SetDlss("ultra-performance"), dlss == "ultra-performance"),
            ]
        } else {
            vec![
                ("Off", Action::SetDlss("off"), dlss == "off"),
                ("Quality", Action::SetDlss("quality"), dlss == "quality"),
                ("Balanced", Action::SetDlss("balanced"), dlss == "balanced"),
                ("Performance", Action::SetDlss("performance"), dlss == "performance"),
                ("Ultra Perf", Action::SetDlss("ultra-performance"), dlss == "ultra-performance"),
                ("DLAA", Action::SetDlss("dlaa"), dlss == "dlaa"),
            ]
        };

        let fg = st.cfg.framegen.clone();
        let fg_items: Vec<(&'static str, Action, bool)> = if !has_dlss {
            vec![("Indisponível nesta GPU", Action::SetFrameGen("0"), true)]
        } else if has_blackwell {
            vec![
                ("Off", Action::SetFrameGen("0"), fg == "0"),
                ("2x", Action::SetFrameGen("2"), fg == "2"),
                ("3x", Action::SetFrameGen("3"), fg == "3"),
                ("4x", Action::SetFrameGen("4"), fg == "4"),
                ("5x", Action::SetFrameGen("5"), fg == "5"),
                ("6x", Action::SetFrameGen("6"), fg == "6"),
            ]
        } else {
            vec![
                ("Off", Action::SetFrameGen("0"), fg == "0"),
                ("2x", Action::SetFrameGen("2"), fg == "2"),
            ]
        };

        let fg_type = st.cfg.fg_type.clone();
        let fg_ready = st.cfg.framegen_ready;
        let mut fg_type_items: Vec<(&'static str, Action, bool)> = if !has_dlss {
            vec![("Sem Frame Gen nativo", Action::SetFgType("auto"), fg_type != "fsr4")]
        } else if has_fg_native {
            vec![
                ("Auto", Action::SetFgType("auto"), fg_type == "auto"),
                ("NVIDIA DLSS", Action::SetFgType("dlss"), fg_type == "dlss"),
                ("AMD FSR 3", Action::SetFgType("fsr"), fg_type == "fsr"),
                ("Deixar FG Pronto", Action::ToggleFrameGenReady, fg_ready),
            ]
        } else if has_2030 {
            vec![
                ("Auto (FSR 3 / MFG)", Action::SetFgType("auto"), fg_type == "auto"),
                ("AMD FSR 3", Action::SetFgType("fsr"), fg_type == "fsr"),
                ("Deixar FG Pronto", Action::ToggleFrameGenReady, fg_ready),
            ]
        } else {
            vec![("Auto", Action::SetFgType("auto"), true)]
        };
        if st.sdks.fsr_installed && fg_type == "fsr4" {
            fg_type_items.push(("FSR 4 (PC)", Action::SetFgType("fsr4"), true));
        }

        let rt = st.cfg.rt.clone();
        let dp = st.cfg.dlss_preset.clone();
        let mut rt_items: Vec<(&'static str, Action, bool)> = vec![
            ("RT Off", Action::SetRt("off"), rt == "off"),
            ("RT Soft", Action::SetRt("software"), rt == "software"),
        ];
        if has_rt_hw {
            rt_items.push(("RT HW", Action::SetRt("hardware"), rt == "hardware"));
        }
        if has_dlss && dlss != "off" {
            rt_items.push(("DLSS Auto", Action::SetDlssPreset(""), dp.is_empty()));
            rt_items.push(("K", Action::SetDlssPreset("k"), dp == "k"));
            rt_items.push(("M", Action::SetDlssPreset("m"), dp == "m"));
        }

        let tq = st.cfg.texture_quality.clone();
        let amb = st.cfg.ambient.clone();
        let shp = st.cfg.sharpen.clone();
        let mut extra_items: Vec<(&'static str, Action, bool)> = vec![
            ("Text. Full", Action::SetTexQuality(""), tq.is_empty() || tq == "full"),
            ("High", Action::SetTexQuality("high"), tq == "high"),
            ("Médio", Action::SetTexQuality("medium"), tq == "medium"),
            ("Half", Action::SetTexQuality("half"), tq == "half"),
            ("Low", Action::SetTexQuality("low"), tq == "low"),
            ("Luz Suave", Action::SetAmbient("0.5"), amb == "0.5"),
            ("Luz 0.8", Action::SetAmbient(""), amb.is_empty()),
            ("Luz 1.0", Action::SetAmbient("1.0"), amb == "1.0"),
        ];
        if has_dlss && dlss != "off" {
            extra_items.push(("Sharpen Off", Action::SetSharpen(""), shp.is_empty() || shp == "0"));
            extra_items.push(("Sharpen 0.5", Action::SetSharpen("0.5"), shp == "0.5"));
        }

        let left_h = measure_chips_rows(
            lw,
            &[
                &preset_items,
                &console_items,
                &fps_items,
                &res_items,
                &face_items,
                &screen_items,
            ],
            dpi,
        );
        let right_h = measure_chips_rows(
            rw,
            &[&dlss_items, &fg_items, &fg_type_items, &rt_items, &extra_items],
            dpi,
        );
        let card_h = left_h.max(right_h);

        fill_round_card(
            dc,
            RECT { left: lx, top: y, right: lx + col_w, bottom: y + card_h },
            scale(12, dpi),
            colors::CARD,
            colors::BORDER,
            1,
        );
        fill_round_card(
            dc,
            RECT { left: rx, top: y, right: rx + col_w, bottom: y + card_h },
            scale(12, dpi),
            colors::CARD,
            colors::BORDER,
            1,
        );

        let mut ly = y + s(14);
        draw_text(
            dc,
            "Desempenho, FPS & Correções",
            RECT { left: lx + s(14), top: ly, right: lx + s(14) + lw, bottom: ly + s(22) },
            14,
            700,
            colors::LILAC,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            dpi,
            false,
        );
        ly += s(28);
        ly = draw_chips_row(dc, st, [lx + s(14), ly, lw], preset_title, &preset_items, dpi);
        ly = draw_chips_row(dc, st, [lx + s(14), ly, lw], "Perfil de Console (VRAM)", &console_items, dpi);
        ly = draw_chips_row(dc, st, [lx + s(14), ly, lw], "Limite de FPS (Timer de Alta Precisão)", &fps_items, dpi);
        ly = draw_chips_row(dc, st, [lx + s(14), ly, lw], "Resolução de Saída", &res_items, dpi);
        ly = draw_chips_row(dc, st, [lx + s(14), ly, lw], "Correção de Rostos & Bonecos (Sem Pixel)", &face_items, dpi);
        ly = draw_chips_row(dc, st, [lx + s(14), ly, lw], "Tela, HDR & Controles", &screen_items, dpi);

        let mut ry = y + s(14);
        draw_text(
            dc,
            if has_dlss {
                "DLSS · Frame Gen · Qualidade Visual"
            } else {
                "Escala Nativa · Ray Tracing · Qualidade"
            },
            RECT { left: rx + s(14), top: ry, right: rx + s(14) + rw, bottom: ry + s(22) },
            14,
            700,
            colors::PINK,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            dpi,
            false,
        );
        ry += s(28);
        ry = draw_chips_row(dc, st, [rx + s(14), ry, rw], "Upscaler", &dlss_items, dpi);
        ry = draw_chips_row(dc, st, [rx + s(14), ry, rw], "Frame Generation", &fg_items, dpi);
        ry = draw_chips_row(dc, st, [rx + s(14), ry, rw], "Motor Frame Gen", &fg_type_items, dpi);
        ry = draw_chips_row(dc, st, [rx + s(14), ry, rw], if has_dlss { "Ray Tracing & Preset DLSS" } else { "Ray Tracing" }, &rt_items, dpi);
        ry = draw_chips_row(dc, st, [rx + s(14), ry, rw], "Texturas, Luz Indireta & Nitidez", &extra_items, dpi);

        let content_end = (ly.max(ry).max(y + card_h) + st.scroll_y) - body_top + s(16);
        st.max_scroll = (content_end - (body_bot - body_top)).max(0);
    }

    fn paint_precompile_tab(
        dc: windows_sys::Win32::Graphics::Gdi::HDC,
        client: RECT,
        st: &mut AppState,
        body_top: i32,
        body_bot: i32,
        dpi: i32,
    ) {
        let s = |v| scale(v, dpi);
        let pad_l = s(20);
        let pad_r = s(26);
        let full_w = (client.right - pad_l - pad_r).max(s(440));
        let mut y = body_top;

        // Top Progress Card
        let prog_h = s(218);
        fill_round_card(
            dc,
            RECT { left: pad_l, top: y, right: pad_l + full_w, bottom: y + prog_h },
            scale(14, dpi),
            colors::CARD,
            colors::BORDER_GLOW,
            1,
        );

        draw_text(
            dc,
            &st.precompile.stage_label,
            RECT { left: pad_l + s(18), top: y + s(14), right: pad_l + full_w - s(130), bottom: y + s(40) },
            16,
            700,
            colors::TEXT,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
            dpi,
            false,
        );
        let pct_str = format!("{:.1}%", st.precompile.overall_pct);
        draw_text(
            dc,
            &pct_str,
            RECT { left: pad_l + full_w - s(130), top: y + s(10), right: pad_l + full_w - s(18), bottom: y + s(44) },
            22,
            700,
            colors::PINK,
            DT_RIGHT | DT_VCENTER | DT_SINGLELINE,
            dpi,
            false,
        );

        draw_progress_bar(
            dc,
            RECT { left: pad_l + s(18), top: y + s(50), right: pad_l + full_w - s(18), bottom: y + s(72) },
            st.precompile.overall_pct,
            dpi,
        );

        draw_text(
            dc,
            &st.precompile.detail_label,
            RECT { left: pad_l + s(18), top: y + s(80), right: pad_l + full_w - s(18), bottom: y + s(102) },
            13,
            500,
            colors::LILAC,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
            dpi,
            false,
        );

        let metrics = format!(
            "Shaders em Cache: {}   |   Arquivos: {}/{}   |   Pipelines GPU: {}/{}   |   Biblioteca: {}/{}",
            st.precompile.shaders_cached,
            st.precompile.file_done,
            st.precompile.file_total,
            st.precompile.pipe_done,
            st.precompile.pipe_total,
            st.precompile.lib_done,
            st.precompile.lib_total,
        );
        draw_text(
            dc,
            &metrics,
            RECT { left: pad_l + s(18), top: y + s(106), right: pad_l + full_w - s(18), bottom: y + s(126) },
            12,
            400,
            colors::MUTED,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
            dpi,
            true,
        );

        let auto_lbl = if st.cfg.auto_launch_after_precompile {
            "[x] Abrir o game automaticamente quando concluir (100%)"
        } else {
            "[ ] Abrir o game automaticamente quando concluir (100%)"
        };
        draw_button(
            dc,
            st,
            RECT { left: pad_l + s(18), top: y + s(134), right: pad_l + s(460), bottom: y + s(162) },
            auto_lbl,
            Action::ToggleAutoLaunch,
            btn_style(st.cfg.auto_launch_after_precompile, false),
            dpi,
        );

        let left_btn_w = if st.precompile.active { s(260) } else { s(325) };
        let open_x = pad_l + s(18) + left_btn_w + s(12);
        let open_w = s(272);
        if st.precompile.active {
            draw_button(
                dc,
                st,
                RECT { left: pad_l + s(18), top: y + s(170), right: pad_l + s(18) + left_btn_w, bottom: y + s(202) },
                "Cancelar Pré-compilação",
                Action::CancelPrecompile,
                BtnStyle::Normal,
                dpi,
            );
        } else {
            draw_button(
                dc,
                st,
                RECT { left: pad_l + s(18), top: y + s(170), right: pad_l + s(18) + left_btn_w, bottom: y + s(202) },
                "Iniciar Pré-compilação em Segundo Plano",
                Action::StartPrecompile,
                BtnStyle::Primary,
                dpi,
            );
        }
        draw_button(
            dc,
            st,
            RECT {
                left: open_x,
                top: y + s(170),
                right: (open_x + open_w).min(pad_l + full_w - s(14)),
                bottom: y + s(202),
            },
            "Abrir %LOCALAPPDATA%\\Rafx",
            Action::OpenRafxFolder,
            BtnStyle::Normal,
            dpi,
        );

        y += prog_h + s(12);

        // Live Log Card stretches cleanly to fill remaining height with independent scroll
        let log_h = (body_bot - y - s(10)).max(s(200));
        paint_log_card(
            dc,
            st,
            RECT { left: pad_l, top: y, right: pad_l + full_w, bottom: y + log_h },
            "Log da Pré-compilação em Segundo Plano (Use roda do mouse ou barra à direita)",
            colors::MINT,
            dpi,
        );
        st.max_scroll = 0;
    }

    fn paint_downloads_tab(
        dc: windows_sys::Win32::Graphics::Gdi::HDC,
        client: RECT,
        st: &mut AppState,
        body_top: i32,
        body_bot: i32,
        dpi: i32,
    ) {
        let s = |v| scale(v, dpi);
        let pad_l = s(20);
        let pad_r = s(26);
        let full_w = (client.right - pad_l - pad_r).max(s(440));
        let gap = s(12);
        let half_w = (full_w - gap) / 2;
        let mut y = body_top - st.scroll_y;

        let cards = [
            (
                "DirectX 12 Agility SDK",
                "Necessário no Windows 10 (Shader Model 6.6). Sem ele, DX12 pode recusar shaders (~22 MB).",
                st.sdks.d3d12_installed,
                "get-d3d12",
                "D3D12 Agility SDK",
            ),
            (
                "NVIDIA DLSS + Streamline",
                "Ativa DLSS Super Resolution e DLSS Frame Generation nas placas RTX (~70 MB).",
                st.sdks.dlss_installed,
                "get-dlss",
                "NVIDIA DLSS SDK",
            ),
            (
                "AMD FidelityFX FSR 3",
                "Arquivos FidelityFX SDK (para Frame Gen em RTX 20/30; em Radeon use FidelityFX do jogo).",
                st.sdks.fsr_installed,
                "get-fsr",
                "AMD FSR 3 SDK",
            ),
            (
                "MFG Unlocker (RTX 20 / 30)",
                if st.sdks.mfg_needed {
                    "Recomendado na sua GPU RTX 20/30 para liberar DLSS Frame Generation (~5 MB)."
                } else {
                    "Opcional: habilita Frame Gen DLSS em RTX 20/30 (~5 MB)."
                },
                st.sdks.mfg_installed,
                "get-mfg",
                "MFG Unlocker",
            ),
        ];

        for (i, (title, desc, installed, cmd, label)) in cards.into_iter().enumerate() {
            let cx = pad_l + (i as i32 % 2) * (half_w + gap);
            let cy = y + (i as i32 / 2) * s(112);
            let card = RECT { left: cx, top: cy, right: cx + half_w, bottom: cy + s(100) };
            fill_round_card(dc, card, scale(12, dpi), colors::CARD, colors::BORDER, 1);
            draw_text(
                dc,
                title,
                RECT { left: cx + s(14), top: cy + s(10), right: cx + half_w - s(125), bottom: cy + s(32) },
                14,
                700,
                colors::TEXT,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
                dpi,
                false,
            );
            draw_text(
                dc,
                if installed { "Instalado ✓" } else { "Não instalado" },
                RECT { left: cx + half_w - s(120), top: cy + s(10), right: cx + half_w - s(14), bottom: cy + s(32) },
                12,
                600,
                if installed { colors::MINT } else { colors::AMBER },
                DT_RIGHT | DT_VCENTER | DT_SINGLELINE,
                dpi,
                false,
            );
            draw_text(
                dc,
                desc,
                RECT { left: cx + s(14), top: cy + s(34), right: cx + half_w - s(14), bottom: cy + s(54) },
                11,
                400,
                colors::MUTED,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
                dpi,
                false,
            );
            let btn_lbl = if st.download_busy.as_deref() == Some(label) {
                "Baixando..."
            } else if installed {
                "Reinstalar / Atualizar"
            } else {
                "Baixar e Instalar"
            };
            draw_button(
                dc,
                st,
                RECT { left: cx + s(14), top: cy + s(60), right: cx + s(204), bottom: cy + s(90) },
                btn_lbl,
                Action::DownloadSdk { label, cmd },
                btn_style(false, !installed),
                dpi,
            );
        }

        y += s(232);

        // Cache & %LOCALAPPDATA%\Rafx Card
        let cache_h = s(126);
        fill_round_card(
            dc,
            RECT { left: pad_l, top: y, right: pad_l + full_w, bottom: y + cache_h },
            scale(12, dpi),
            colors::CARD_ALT,
            colors::BORDER_GLOW,
            1,
        );
        let folder_line = format!("Pasta Oficial Rafx: {}", home_dir().display());
        draw_text(
            dc,
            &folder_line,
            RECT { left: pad_l + s(14), top: y + s(12), right: pad_l + full_w - s(14), bottom: y + s(34) },
            13,
            700,
            colors::LILAC,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
            dpi,
            false,
        );
        let sizes = format!(
            "Shaders: {} MB  ·  Pipelines: {} MB  ·  Imagens PE: {} MB  ·  Saves: {} MB  ·  Logs: {} MB  ·  Book: {}",
            st.sdks.shaders_mb,
            st.sdks.pipelines_mb,
            st.sdks.images_mb,
            st.sdks.saves_mb,
            st.sdks.logs_mb,
            if st.sdks.known_pipelines_ready { "Sim ✓" } else { "Aguardando Pré-compilação" }
        );
        draw_text(
            dc,
            &sizes,
            RECT { left: pad_l + s(14), top: y + s(40), right: pad_l + full_w - s(14), bottom: y + s(62) },
            12,
            400,
            colors::TEXT,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
            dpi,
            true,
        );
        draw_button(
            dc,
            st,
            RECT { left: pad_l + s(14), top: y + s(74), right: pad_l + s(274), bottom: y + s(108) },
            "Abrir %LOCALAPPDATA%\\Rafx",
            Action::OpenRafxFolder,
            BtnStyle::Normal,
            dpi,
        );
        draw_button(
            dc,
            st,
            RECT { left: pad_l + s(286), top: y + s(74), right: pad_l + s(506), bottom: y + s(108) },
            "Limpar Shaders / Pipelines",
            Action::ClearShaders,
            BtnStyle::Normal,
            dpi,
        );
        draw_button(
            dc,
            st,
            RECT { left: pad_l + s(518), top: y + s(74), right: pad_l + s(684), bottom: y + s(108) },
            "Atualizar Status",
            Action::RefreshStatus,
            BtnStyle::Normal,
            dpi,
        );

        let dl_y = y + cache_h + s(12);
        let dl_h = ((body_bot - dl_y - s(10)).max(s(175))).min(s(320));
        paint_log_card(
            dc,
            st,
            RECT { left: pad_l, top: dl_y, right: pad_l + full_w, bottom: dl_y + dl_h },
            "Atividade & Logs Recentes (Use roda do mouse ou barra à direita)",
            colors::PINK,
            dpi,
        );

        let content_end = (dl_y + dl_h + st.scroll_y) - body_top + s(12);
        st.max_scroll = (content_end - (body_bot - body_top)).max(0);
    }

    fn scroll_drag(track: RECT, thumb: RECT, mouse_y: i32, start_y: i32, start_scroll: i32, max_scroll: i32) -> i32 {
        let travel = ((track.bottom - track.top) - (thumb.bottom - thumb.top)).max(1);
        let dy = mouse_y - start_y;
        let delta = ((dy as i64 * max_scroll as i64) / travel as i64) as i32;
        (start_scroll + delta).clamp(0, max_scroll)
    }

    fn jump_track(track: RECT, mouse_y: i32, visible: i32, max_scroll: i32) -> i32 {
        let th = (track.bottom - track.top).max(1);
        let ratio = ((mouse_y - track.top) as f32 / th as f32).clamp(0.0, 1.0);
        let target = (ratio * (max_scroll + visible) as f32) as i32 - visible / 2;
        target.clamp(0, max_scroll)
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        let pt = || POINT {
            x: (lparam & 0xFFFF) as i16 as i32,
            y: ((lparam >> 16) & 0xFFFF) as i16 as i32,
        };
        match msg {
            WM_ERASEBKGND => return 1,
            WM_GETMINMAXINFO => {
                let dpi = dpi_of(hwnd);
                // SAFETY: `lparam` points to Windows-owned `MINMAXINFO` struct during `WM_GETMINMAXINFO`.
                let info = unsafe { &mut *(lparam as *mut MINMAXINFO) };
                info.ptMinTrackSize.x = scale(MIN_WINDOW_W, dpi);
                info.ptMinTrackSize.y = scale(MIN_WINDOW_H, dpi);
                return 0;
            }
            WM_SIZE => {
                // SAFETY: invalidates entire client area on resize for crisp redraw.
                unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
                return 0;
            }
            WM_WORKER_EVENT => {
                {
                    let mut guard = lock_state();
                    if let Some(st) = guard.as_mut() {
                        while let Ok(ev) = st.rx.try_recv() {
                            st.handle_event(ev);
                        }
                    }
                }
                // SAFETY: triggers repaint with updated background progress.
                unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
                return 0;
            }
            WM_LBUTTONDOWN => {
                let p = pt();
                let mut started = false;
                let mut repaint = false;
                {
                    let mut guard = lock_state();
                    if let Some(st) = guard.as_mut() {
                        if let Some(thumb) = st.log_thumb_rect
                            && rect_contains(thumb, p)
                        {
                            st.dragging = Some((DragBar::LogScroll, p.y, st.log_scroll));
                            st.log_auto_follow = false;
                            st.suppress_click = true;
                            started = true;
                        } else if st.log_max_scroll > 0 && rect_contains(st.log_track_rect, p) {
                            st.log_auto_follow = false;
                            st.log_scroll = jump_track(st.log_track_rect, p.y, st.log_visible_rows, st.log_max_scroll);
                            st.log_auto_follow = st.log_scroll >= st.log_max_scroll;
                            st.suppress_click = true;
                            repaint = true;
                        } else if let Some(thumb) = st.main_thumb_rect
                            && rect_contains(thumb, p)
                        {
                            st.dragging = Some((DragBar::MainScroll, p.y, st.scroll_y));
                            st.suppress_click = true;
                            started = true;
                        } else if st.max_scroll > 0 && rect_contains(st.main_track_rect, p) {
                            st.scroll_y = jump_track(st.main_track_rect, p.y, st.body_span_h, st.max_scroll);
                            st.suppress_click = true;
                            repaint = true;
                        }
                    }
                }
                if started {
                    // SAFETY: captures mouse until thumb drag releases.
                    unsafe { SetCapture(hwnd) };
                }
                if repaint {
                    // SAFETY: repaints updated track jump cleanly.
                    unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
                }
                return 0;
            }
            WM_MOUSEMOVE => {
                let p = pt();
                let changed = {
                    let mut guard = lock_state();
                    guard.as_mut().is_some_and(|st| {
                        if let Some((bar, start_y, start_scroll)) = st.dragging {
                            match bar {
                                DragBar::LogScroll => {
                                    if let Some(thumb) = st.log_thumb_rect {
                                        let next = scroll_drag(
                                            st.log_track_rect,
                                            thumb,
                                            p.y,
                                            start_y,
                                            start_scroll,
                                            st.log_max_scroll,
                                        );
                                        let diff = next != st.log_scroll;
                                        st.log_scroll = next;
                                        st.log_auto_follow = next >= st.log_max_scroll;
                                        return diff;
                                    }
                                }
                                DragBar::MainScroll => {
                                    if let Some(thumb) = st.main_thumb_rect {
                                        let next = scroll_drag(
                                            st.main_track_rect,
                                            thumb,
                                            p.y,
                                            start_y,
                                            start_scroll,
                                            st.max_scroll,
                                        );
                                        let diff = next != st.scroll_y;
                                        st.scroll_y = next;
                                        return diff;
                                    }
                                }
                            }
                            return false;
                        }
                        let next = st.hits.iter().position(|h| rect_contains(h.rect, p));
                        let diff = st.hover != next;
                        st.hover = next;
                        diff
                    })
                };
                if changed {
                    // SAFETY: updates hover/drag feedback cleanly.
                    unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
                }
                return 0;
            }
            WM_LBUTTONUP => {
                let p = pt();
                let (was_drag, action) = {
                    let mut guard = lock_state();
                    if let Some(st) = guard.as_mut() {
                        let drag = st.dragging.take().is_some();
                        let skip = st.suppress_click;
                        st.suppress_click = false;
                        if drag || skip {
                            (drag, None)
                        } else {
                            let act = st.hits.iter().find(|h| rect_contains(h.rect, p)).map(|h| h.action.clone());
                            (false, act)
                        }
                    } else {
                        (false, None)
                    }
                };
                if was_drag {
                    // SAFETY: balances earlier `SetCapture`.
                    unsafe { ReleaseCapture() };
                    return 0;
                }
                if let Some(act) = action {
                    let mut guard = lock_state();
                    if let Some(st) = guard.as_mut() {
                        st.trigger_action(act);
                    }
                    // SAFETY: redraws after button state change.
                    unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
                }
                return 0;
            }
            WM_MOUSEWHEEL => {
                let delta = ((wparam >> 16) as u16) as i16 as i32;
                let mut client_pt = pt();
                // SAFETY: `WM_MOUSEWHEEL` delivers screen coordinates; convert to window client space.
                unsafe { ScreenToClient(hwnd, &mut client_pt) };
                let changed = {
                    let mut guard = lock_state();
                    guard.as_mut().is_some_and(|st| {
                        if st.log_max_scroll > 0 && rect_contains(st.log_rect, client_pt) {
                            let prev = st.log_scroll;
                            let lines_step = (delta * 3) / 120;
                            let step = if lines_step == 0 { delta.signum() * 3 } else { lines_step };
                            st.log_scroll = (st.log_scroll - step).clamp(0, st.log_max_scroll);
                            st.log_auto_follow = st.log_scroll >= st.log_max_scroll;
                            st.log_scroll != prev
                        } else if st.max_scroll > 0 {
                            let prev = st.scroll_y;
                            let step = (delta / 120) * 36;
                            st.scroll_y = (st.scroll_y - step).clamp(0, st.max_scroll);
                            st.scroll_y != prev
                        } else {
                            false
                        }
                    })
                };
                if changed {
                    // SAFETY: repaints scrolled controls or log viewport cleanly.
                    unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
                }
                return 0;
            }
            WM_PAINT => {
                // SAFETY: standard double-buffered Win32 `BeginPaint` -> `BitBlt` -> `EndPaint`.
                unsafe {
                    let mut ps: PAINTSTRUCT = std::mem::zeroed();
                    let dc = BeginPaint(hwnd, &mut ps);
                    let mut client: RECT = std::mem::zeroed();
                    GetClientRect(hwnd, &mut client);
                    let mem = CreateCompatibleDC(dc);
                    let bmp = CreateCompatibleBitmap(dc, client.right, client.bottom);
                    let old = SelectObject(mem, bmp);
                    let dpi = dpi_of(hwnd);
                    {
                        let mut guard = lock_state();
                        if let Some(st) = guard.as_mut() {
                            paint(mem, client, st, dpi);
                        }
                    }
                    BitBlt(dc, 0, 0, client.right, client.bottom, mem, 0, 0, SRCCOPY);
                    SelectObject(mem, old);
                    DeleteObject(bmp);
                    DeleteDC(mem);
                    EndPaint(hwnd, &ps);
                }
                return 0;
            }
            WM_CLOSE => {
                if let Some(st) = lock_state().as_ref() {
                    st.procs.kill_precompile();
                }
                // SAFETY: closes main launcher window.
                unsafe { windows_sys::Win32::UI::WindowsAndMessaging::DestroyWindow(hwnd) };
                return 0;
            }
            WM_DESTROY => {
                // SAFETY: ends Win32 message loop cleanly.
                unsafe { PostQuitMessage(0) };
                return 0;
            }
            _ => {}
        }
        // SAFETY: forwards unhandled window messages to default Win32 handler.
        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    }

    pub fn run() {
        // SAFETY: sets high-DPI awareness once before creating window.
        unsafe {
            let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        }
        let mut st = AppState::new();
        let tx = st.tx.clone();

        // SAFETY: registers Win32 window class and spawns main Rafx Launcher window.
        let hwnd = unsafe {
            let instance = GetModuleHandleW(std::ptr::null());
            let class = wide("RafxLauncherWindow");
            let wc = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(wnd_proc),
                hInstance: instance,
                hCursor: LoadCursorW(std::ptr::null_mut(), IDC_ARROW),
                hIcon: LoadIconW(instance, std::ptr::without_provenance(1)),
                lpszClassName: class.as_ptr(),
                ..std::mem::zeroed()
            };
            RegisterClassExW(&wc);
            let title = wide("Americas | Rafx Launcher ♥");
            let w = WINDOW_W;
            let h = WINDOW_H;
            let x = ((GetSystemMetrics(SM_CXSCREEN) - w) / 2).max(0);
            let y = ((GetSystemMetrics(SM_CYSCREEN) - h) / 2).max(0);
            CreateWindowExW(
                0,
                class.as_ptr(),
                title.as_ptr(),
                WS_OVERLAPPEDWINDOW,
                x,
                y,
                w,
                h,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                instance,
                std::ptr::null(),
            )
        };
        if hwnd.is_null() {
            return;
        }
        st.hwnd = hwnd as usize;
        *lock_state() = Some(st);
        theme::apply_dwm_purple_frame(hwnd);

        // Background initial probes so window opens instantly without blocking UI.
        let hwnd_raw = hwnd as usize;
        let tx_hw = tx.clone();
        std::thread::spawn(move || {
            let hw = probe_hardware();
            worker::notify(hwnd_raw, &tx_hw, WorkerEvent::HardwareReady(hw));
        });
        std::thread::spawn(move || {
            let found = detect_game_exe();
            worker::notify(hwnd_raw, &tx, WorkerEvent::GameFound(found));
        });

        // SAFETY: shows window and dispatches Win32 message loop until closed.
        unsafe {
            ShowWindow(hwnd, SW_SHOW);
            SetForegroundWindow(hwnd);
            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
}

pub fn run() {
    ui::run();
}
