#![cfg_attr(all(not(debug_assertions), not(test)), windows_subsystem = "windows")]

//! Dark Roxo Cute GUI Launcher for the **Rafx** fork.
//! Exposes NVIDIA DLSS, AMD FSR 3/4, Frame Gen, 30 FPS pacing, face fix, 1-click SDK downloads,
//! %LOCALAPPDATA%\Rafx cache management, and background full-game/shader precompilation (%).

mod model;
mod theme;
mod worker;

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, mpsc};

use model::{HardwareInfo, LauncherConfig, PrecompileState, SdkStatus, Tab, home_dir, inspect_sdks, load_config, save_config};
use theme::{colors, draw_cute_heart, draw_gradient_bar, draw_progress_bar, draw_text, fill_rect, fill_round_card, scale, wide};
use worker::{ActiveProcesses, WM_WORKER_EVENT, WorkerEvent, detect_game_exe, launcher_dir, open_folder, pick_game_exe_dialog, probe_hardware, spawn_full_precompile, spawn_rafx_command};

const WINDOW_W: i32 = 1020;
const WINDOW_H: i32 = 720;
const DT_LEFT: u32 = 0x0;
const DT_CENTER: u32 = 0x1;
const DT_RIGHT: u32 = 0x2;
const DT_VCENTER: u32 = 0x4;
const DT_SINGLELINE: u32 = 0x20;
const DT_END_ELLIPSIS: u32 = 0x8000;

#[derive(Clone, PartialEq, Eq)]
enum Action {
    SwitchTab(Tab),
    PickGame,
    AutoDetectGame,
    SetConsole(&'static str),
    SetPreset(&'static str),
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
}

#[derive(Clone)]
struct HitRegion {
    rect: windows_sys::Win32::Foundation::RECT,
    action: Action,
}

struct AppState {
    tab: Tab,
    cfg: LauncherConfig,
    hw: HardwareInfo,
    sdks: SdkStatus,
    precompile: PrecompileState,
    game_running: bool,
    download_busy: Option<String>,
    status_banner: String,
    logs: VecDeque<String>,
    hits: Vec<HitRegion>,
    hover: Option<usize>,
    scroll_y: i32,
    max_scroll: i32,
    procs: Arc<ActiveProcesses>,
    tx: mpsc::Sender<WorkerEvent>,
    rx: mpsc::Receiver<WorkerEvent>,
    hwnd: usize,
}

impl AppState {
    fn new() -> Self {
        rafx_core::renamed::carry_over_with(true);
        let cfg = load_config();
        let hw = HardwareInfo::default();
        let sdks = inspect_sdks(&launcher_dir(), &hw);
        let (tx, rx) = mpsc::channel();
        Self {
            tab: Tab::Play,
            cfg,
            hw,
            sdks,
            precompile: PrecompileState::default(),
            game_running: false,
            download_busy: None,
            status_banner: "Configurações salvas automaticamente em %LOCALAPPDATA%\\Rafx".to_owned(),
            logs: VecDeque::from([
                "Rafx Launcher pronto — Americas | Rafx ♥ (30 FPS Real + Face Fix ON)".to_owned(),
            ]),
            hits: Vec::new(),
            hover: None,
            scroll_y: 0,
            max_scroll: 0,
            procs: Arc::new(ActiveProcesses::default()),
            tx,
            rx,
            hwnd: 0,
        }
    }

    fn push_log(&mut self, line: String) {
        if self.logs.len() >= 120 {
            self.logs.pop_front();
        }
        self.logs.push_back(line);
    }

    fn persist(&mut self) {
        if let Err(e) = save_config(&self.cfg) {
            self.status_banner = format!("Aviso ao salvar configurações: {e}");
        }
    }

    fn refresh_sdks(&mut self) {
        self.sdks = inspect_sdks(&launcher_dir(), &self.hw);
    }

    fn handle_event(&mut self, ev: WorkerEvent) {
        match ev {
            WorkerEvent::HardwareReady(hw) => {
                self.hw = hw;
                self.refresh_sdks();
            }
            WorkerEvent::GameFound(Some(exe)) => {
                if self.cfg.game_exe.is_none() {
                    self.cfg.game_exe = Some(exe.clone());
                    self.persist();
                    self.push_log(format!("Jogo detectado: {}", exe.display()));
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
                self.status_banner = match error {
                    None => format!("{label} instalado com sucesso em %LOCALAPPDATA%\\Rafx!"),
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

    fn trigger_action(&mut self, action: Action) {
        match action {
            Action::SwitchTab(tab) => {
                self.tab = tab;
                self.scroll_y = 0;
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
            Action::SetConsole(v) => { self.cfg.console = v.to_owned(); self.persist(); }
            Action::SetPreset(v) => { self.cfg.preset = v.to_owned(); self.persist(); }
            Action::SetFps(v) => { self.cfg.fps = v.to_owned(); self.persist(); }
            Action::SetRes(v) => { self.cfg.res = v.to_owned(); self.persist(); }
            Action::SetDlss(v) => { self.cfg.dlss = v.to_owned(); self.persist(); }
            Action::SetDlssPreset(v) => { self.cfg.dlss_preset = v.to_owned(); self.persist(); }
            Action::SetFrameGen(v) => { self.cfg.framegen = v.to_owned(); self.persist(); }
            Action::SetFgType(v) => { self.cfg.fg_type = v.to_owned(); self.persist(); }
            Action::ToggleFrameGenReady => { self.cfg.framegen_ready = !self.cfg.framegen_ready; self.persist(); }
            Action::ToggleFaceFix => { self.cfg.face_fix = !self.cfg.face_fix; self.persist(); }
            Action::SetRt(v) => { self.cfg.rt = v.to_owned(); self.persist(); }
            Action::SetAmbient(v) => { self.cfg.ambient = v.to_owned(); self.persist(); }
            Action::SetTexQuality(v) => { self.cfg.texture_quality = v.to_owned(); self.persist(); }
            Action::SetSharpen(v) => { self.cfg.sharpen = v.to_owned(); self.persist(); }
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
                self.status_banner = "Status dos SDKs e cache Rafx atualizado!".to_owned();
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
    use super::*;
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::{
        BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject,
        EndPaint, IntersectClipRect, InvalidateRect, PAINTSTRUCT, SRCCOPY, SelectClipRgn,
        SelectObject,
    };
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::HiDpi::{
        DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForWindow, SetProcessDpiAwarenessContext,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CS_HREDRAW, CS_VREDRAW, CreateWindowExW, DefWindowProcW, DispatchMessageW, GetClientRect,
        GetMessageW, GetSystemMetrics, IDC_ARROW, LoadCursorW, LoadIconW, MSG, PostQuitMessage,
        RegisterClassExW, SM_CXSCREEN, SM_CYSCREEN, SW_SHOW, SetForegroundWindow, ShowWindow,
        TranslateMessage, WM_CLOSE, WM_DESTROY, WM_ERASEBKGND, WM_LBUTTONUP, WM_MOUSEMOVE,
        WM_MOUSEWHEEL, WM_PAINT, WM_SIZE, WNDCLASSEXW, WS_OVERLAPPEDWINDOW,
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

    fn draw_chips_row(
        dc: windows_sys::Win32::Graphics::Gdi::HDC,
        st: &mut AppState,
        bounds: [i32; 3],
        title: &str,
        items: &[(&str, Action, bool)],
        dpi: i32,
    ) -> i32 {
        let [x, y, w] = bounds;
        let s = |v| scale(v, dpi);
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
        let mut cx = x;
        let mut cy = y + s(24);
        let h = s(28);
        let gap = s(6);
        for (label, action, active) in items {
            let chip_w = (s(22) + s((label.chars().count() as i32) * 7)).clamp(s(58), w);
            if cx + chip_w > x + w && cx > x {
                cx = x;
                cy += h + gap;
            }
            let r = RECT { left: cx, top: cy, right: cx + chip_w, bottom: cy + h };
            draw_button(dc, st, r, label, action.clone(), btn_style(*active, false), dpi);
            cx += chip_w + gap;
        }
        cy + h + s(12)
    }

    fn paint(dc: windows_sys::Win32::Graphics::Gdi::HDC, client: RECT, st: &mut AppState, dpi: i32) {
        let s = |v| scale(v, dpi);
        st.hits.clear();

        fill_rect(dc, client, colors::BG);
        draw_gradient_bar(dc, 0, 0, client.right, s(4));

        // Top Header Card
        let header_h = s(98);
        fill_rect(dc, RECT { left: 0, top: s(4), right: client.right, bottom: header_h }, colors::HEADER);
        fill_rect(dc, RECT { left: 0, top: header_h - 1, right: client.right, bottom: header_h }, colors::BORDER);

        draw_text(
            dc,
            "Rafx Launcher",
            RECT { left: s(20), top: s(14), right: s(260), bottom: s(46) },
            23,
            700,
            colors::TEXT,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            dpi,
            false,
        );
        draw_cute_heart(dc, s(174), s(21), s(3));
        draw_text(
            dc,
            &st.hw.summary(),
            RECT { left: s(20), top: s(46), right: client.right - s(20), bottom: s(64) },
            11,
            400,
            colors::LILAC,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
            dpi,
            false,
        );

        // Navigation Tabs
        let tabs = [
            ("1. Jogar & Config", Tab::Play),
            ("2. Pré-compilar Shaders (%)", Tab::Precompile),
            ("3. Downloads (AMD/NVIDIA) & Pasta", Tab::Downloads),
        ];
        let mut tx = s(20);
        let tab_y = s(68);
        let tab_h = s(24);
        for (label, tab) in tabs {
            let tw = s(185) + if tab == Tab::Downloads { s(55) } else { s(20) };
            let r = RECT { left: tx, top: tab_y, right: tx + tw, bottom: tab_y + tab_h };
            draw_button(dc, st, r, label, Action::SwitchTab(tab), btn_style(st.tab == tab, false), dpi);
            tx += tw + s(8);
        }

        // Scrollable Body Area
        let footer_h = s(64);
        let body_top = header_h + s(10);
        let body_bot = (client.bottom - footer_h).max(body_top + s(80));
        // SAFETY: clipping body region inside DC.
        unsafe { IntersectClipRect(dc, 0, body_top, client.right, body_bot) };

        match st.tab {
            Tab::Play => paint_play_tab(dc, client, st, body_top, body_bot, dpi),
            Tab::Precompile => paint_precompile_tab(dc, client, st, body_top, dpi),
            Tab::Downloads => paint_downloads_tab(dc, client, st, body_top, dpi),
        }

        // Restore full clip before painting the sticky bottom footer bar.
        // SAFETY: resets active GDI clipping region to full memory DC.
        unsafe { SelectClipRgn(dc, std::ptr::null_mut()) };
        let fy = client.bottom - footer_h;
        fill_rect(dc, RECT { left: 0, top: fy, right: client.right, bottom: client.bottom }, colors::HEADER);
        fill_rect(dc, RECT { left: 0, top: fy, right: client.right, bottom: fy + 1 }, colors::BORDER);

        draw_text(
            dc,
            &st.status_banner,
            RECT { left: s(20), top: fy + s(12), right: client.right - s(460), bottom: client.bottom - s(10) },
            12,
            400,
            colors::AMBER,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
            dpi,
            false,
        );

        let pre_btn = RECT {
            left: client.right - s(446),
            top: fy + s(14),
            right: client.right - s(266),
            bottom: fy + s(50),
        };
        draw_button(
            dc,
            st,
            pre_btn,
            if st.precompile.active { "Vendo Progresso (%)" } else { "Pré-compilar Tudo (%)" },
            if st.precompile.active { Action::SwitchTab(Tab::Precompile) } else { Action::StartPrecompile },
            BtnStyle::Normal,
            dpi,
        );

        let play_btn = RECT {
            left: client.right - s(254),
            top: fy + s(12),
            right: client.right - s(20),
            bottom: fy + s(52),
        };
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

    fn paint_play_tab(
        dc: windows_sys::Win32::Graphics::Gdi::HDC,
        client: RECT,
        st: &mut AppState,
        body_top: i32,
        body_bot: i32,
        dpi: i32,
    ) {
        let s = |v| scale(v, dpi);
        let pad = s(20);
        let full_w = (client.right - pad * 2).max(s(400));
        let mut y = body_top - st.scroll_y;

        // Game Path Card
        let game_h = s(76);
        fill_round_card(
            dc,
            RECT { left: pad, top: y, right: pad + full_w, bottom: y + game_h },
            scale(12, dpi),
            colors::CARD,
            colors::BORDER,
            1,
        );
        draw_text(
            dc,
            "Pasta / Executável do Jogo (game_scarlett_master.exe)",
            RECT { left: pad + s(14), top: y + s(10), right: pad + full_w - s(290), bottom: y + s(30) },
            13,
            600,
            colors::PINK,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE,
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
            RECT { left: pad + s(14), top: y + s(36), right: pad + full_w - s(290), bottom: y + s(62) },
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
            RECT { left: pad + full_w - s(276), top: y + s(20), right: pad + full_w - s(148), bottom: y + s(54) },
            "Auto-Detectar",
            Action::AutoDetectGame,
            BtnStyle::Normal,
            dpi,
        );
        draw_button(
            dc,
            st,
            RECT { left: pad + full_w - s(140), top: y + s(20), right: pad + full_w - s(14), bottom: y + s(54) },
            "Procurar Jogo...",
            Action::PickGame,
            BtnStyle::Normal,
            dpi,
        );
        y += game_h + s(12);

        // Two balanced option columns
        let col_gap = s(14);
        let col_w = (full_w - col_gap) / 2;
        let lx = pad;
        let rx = pad + col_w + col_gap;

        let card_h = s(495);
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

        // Left Column: Estabilidade, FPS & Console
        let mut ly = y + s(14);
        let lw = col_w - s(28);
        draw_text(
            dc,
            "Desempenho, 30 FPS Estável & Correções",
            RECT { left: lx + s(14), top: ly, right: lx + s(14) + lw, bottom: ly + s(22) },
            14,
            700,
            colors::LILAC,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            dpi,
            false,
        );
        ly += s(28);

        let console = st.cfg.console.clone();
        ly = draw_chips_row(dc, st, [lx + s(14), ly, lw], "Perfil de Console (VRAM)", &[
            ("Auto GPU", Action::SetConsole("auto"), console == "auto"),
            ("Series S (8GB)", Action::SetConsole("series-s"), console == "series-s"),
            ("Series X (16GB)", Action::SetConsole("series-x"), console == "series-x"),
        ], dpi);

        let preset = st.cfg.preset.clone();
        ly = draw_chips_row(dc, st, [lx + s(14), ly, lw], "Modo de Desempenho", &[
            ("Equilibrado (Estável)", Action::SetPreset("custom"), preset == "custom"),
            ("Ultra Performance", Action::SetPreset("ultra"), preset == "ultra"),
        ], dpi);

        let fps = st.cfg.fps.clone();
        ly = draw_chips_row(dc, st, [lx + s(14), ly, lw], "Limite de FPS (Timer de Alta Precisão)", &[
            ("30 FPS Real", Action::SetFps("30"), fps == "30"),
            ("45 FPS", Action::SetFps("45"), fps == "45"),
            ("60 FPS", Action::SetFps("60"), fps == "60"),
            ("120 FPS", Action::SetFps("120"), fps == "120"),
            ("Livre", Action::SetFps("1000"), fps == "1000"),
        ], dpi);

        let res = st.cfg.res.clone();
        ly = draw_chips_row(dc, st, [lx + s(14), ly, lw], "Resolução de Saída", &[
            ("1080p->1440p", Action::SetRes("1080to1440"), res == "1080to1440"),
            ("1440p Nativo", Action::SetRes("1440"), res == "1440"),
            ("4K (2160p)", Action::SetRes("4k"), res == "4k"),
        ], dpi);

        let face_fix = st.cfg.face_fix;
        ly = draw_chips_row(dc, st, [lx + s(14), ly, lw], "Correção de Rostos & Bonecos (Sem Pixel)", &[
            ("Face Fix ATIVO", Action::ToggleFaceFix, face_fix),
            ("Ignorar (Rápido)", Action::ToggleFaceFix, !face_fix),
        ], dpi);

        let full = st.cfg.fullscreen;
        let mnk = st.cfg.mnk;
        let hdr = st.cfg.hdr.clone();
        let prompts = st.cfg.prompts.clone();
        ly = draw_chips_row(dc, st, [lx + s(14), ly, lw], "Tela, HDR & Controles", &[
            ("Tela Cheia", Action::ToggleFullscreen, full),
            ("Teclado/Mouse", Action::ToggleMnk, mnk),
            ("HDR Auto", Action::SetHdr(""), hdr.is_empty()),
            ("HDR On", Action::SetHdr("1"), hdr == "1"),
            ("Botão PS", Action::SetPrompts("ps"), prompts == "ps"),
            ("Xbox", Action::SetPrompts("xbox"), prompts == "xbox"),
        ], dpi);

        // Right Column: NVIDIA DLSS, AMD FSR, Frame Gen & Extras
        let mut ry = y + s(14);
        let rw = col_w - s(28);
        draw_text(
            dc,
            "NVIDIA DLSS · AMD FSR · Frame Generation",
            RECT { left: rx + s(14), top: ry, right: rx + s(14) + rw, bottom: ry + s(22) },
            14,
            700,
            colors::PINK,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            dpi,
            false,
        );
        ry += s(28);

        let dlss = st.cfg.dlss.clone();
        ry = draw_chips_row(dc, st, [rx + s(14), ry, rw], "Upscaler (DLSS / Qualidade Interna)", &[
            ("Off", Action::SetDlss("off"), dlss == "off"),
            ("Quality", Action::SetDlss("quality"), dlss == "quality"),
            ("Balanced", Action::SetDlss("balanced"), dlss == "balanced"),
            ("Performance", Action::SetDlss("performance"), dlss == "performance"),
            ("Ultra Perf", Action::SetDlss("ultra-performance"), dlss == "ultra-performance"),
            ("DLAA", Action::SetDlss("dlaa"), dlss == "dlaa"),
        ], dpi);

        let fg = st.cfg.framegen.clone();
        ry = draw_chips_row(dc, st, [rx + s(14), ry, rw], "Frame Generation (Multiplicador)", &[
            ("Off", Action::SetFrameGen("0"), fg == "0"),
            ("2x", Action::SetFrameGen("2"), fg == "2"),
            ("3x", Action::SetFrameGen("3"), fg == "3"),
            ("4x", Action::SetFrameGen("4"), fg == "4"),
            ("5x", Action::SetFrameGen("5"), fg == "5"),
            ("6x", Action::SetFrameGen("6"), fg == "6"),
        ], dpi);

        let fg_type = st.cfg.fg_type.clone();
        let fg_ready = st.cfg.framegen_ready;
        ry = draw_chips_row(dc, st, [rx + s(14), ry, rw], "Motor Frame Gen (NVIDIA / AMD)", &[
            ("Auto", Action::SetFgType("auto"), fg_type == "auto"),
            ("NVIDIA DLSS", Action::SetFgType("dlss"), fg_type == "dlss"),
            ("AMD FSR 3", Action::SetFgType("fsr"), fg_type == "fsr"),
            ("FSR 4 (PC)", Action::SetFgType("fsr4"), fg_type == "fsr4"),
            ("Deixar FG Pronto", Action::ToggleFrameGenReady, fg_ready),
        ], dpi);

        let rt = st.cfg.rt.clone();
        let dp = st.cfg.dlss_preset.clone();
        ry = draw_chips_row(dc, st, [rx + s(14), ry, rw], "Ray Tracing & Preset DLSS", &[
            ("RT Off", Action::SetRt("off"), rt == "off"),
            ("RT Soft", Action::SetRt("software"), rt == "software"),
            ("RT HW", Action::SetRt("hardware"), rt == "hardware"),
            ("DLSS Auto", Action::SetDlssPreset(""), dp.is_empty()),
            ("K", Action::SetDlssPreset("k"), dp == "k"),
            ("M", Action::SetDlssPreset("m"), dp == "m"),
        ], dpi);

        let tq = st.cfg.texture_quality.clone();
        let amb = st.cfg.ambient.clone();
        let shp = st.cfg.sharpen.clone();
        ry = draw_chips_row(dc, st, [rx + s(14), ry, rw], "Qualidade, Iluminação Indireta & Nitidez", &[
            ("Text. Full", Action::SetTexQuality(""), tq.is_empty()),
            ("Half", Action::SetTexQuality("half"), tq == "half"),
            ("Luz 0.8", Action::SetAmbient(""), amb.is_empty()),
            ("Luz Off", Action::SetAmbient("0"), amb == "0"),
            ("Sharpen Off", Action::SetSharpen(""), shp.is_empty()),
            ("Sharpen 0.5", Action::SetSharpen("0.5"), shp == "0.5"),
        ], dpi);

        let content_end = (ly.max(ry) + st.scroll_y) - body_top + s(24);
        st.max_scroll = (content_end - (body_bot - body_top)).max(0);
    }

    fn paint_precompile_tab(
        dc: windows_sys::Win32::Graphics::Gdi::HDC,
        client: RECT,
        st: &mut AppState,
        body_top: i32,
        dpi: i32,
    ) {
        let s = |v| scale(v, dpi);
        let pad = s(20);
        let full_w = (client.right - pad * 2).max(s(400));
        let mut y = body_top;

        // Top Progress Card
        let prog_h = s(215);
        fill_round_card(
            dc,
            RECT { left: pad, top: y, right: pad + full_w, bottom: y + prog_h },
            scale(14, dpi),
            colors::CARD,
            colors::BORDER_GLOW,
            1,
        );

        draw_text(
            dc,
            &st.precompile.stage_label,
            RECT { left: pad + s(18), top: y + s(14), right: pad + full_w - s(120), bottom: y + s(40) },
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
            RECT { left: pad + full_w - s(130), top: y + s(10), right: pad + full_w - s(18), bottom: y + s(44) },
            22,
            700,
            colors::PINK,
            DT_RIGHT | DT_VCENTER | DT_SINGLELINE,
            dpi,
            false,
        );

        draw_progress_bar(
            dc,
            RECT { left: pad + s(18), top: y + s(50), right: pad + full_w - s(18), bottom: y + s(72) },
            st.precompile.overall_pct,
            dpi,
        );

        draw_text(
            dc,
            &st.precompile.detail_label,
            RECT { left: pad + s(18), top: y + s(80), right: pad + full_w - s(18), bottom: y + s(102) },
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
            RECT { left: pad + s(18), top: y + s(106), right: pad + full_w - s(18), bottom: y + s(126) },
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
            RECT { left: pad + s(18), top: y + s(134), right: pad + s(430), bottom: y + s(162) },
            auto_lbl,
            Action::ToggleAutoLaunch,
            btn_style(st.cfg.auto_launch_after_precompile, false),
            dpi,
        );

        if st.precompile.active {
            draw_button(
                dc,
                st,
                RECT { left: pad + s(18), top: y + s(170), right: pad + s(270), bottom: y + s(202) },
                "Cancelar Pré-compilação",
                Action::CancelPrecompile,
                BtnStyle::Normal,
                dpi,
            );
        } else {
            draw_button(
                dc,
                st,
                RECT { left: pad + s(18), top: y + s(170), right: pad + s(320), bottom: y + s(202) },
                "Iniciar Pré-compilação em Segundo Plano",
                Action::StartPrecompile,
                BtnStyle::Primary,
                dpi,
            );
        }
        draw_button(
            dc,
            st,
            RECT { left: pad + s(332), top: y + s(170), right: pad + s(530), bottom: y + s(202) },
            "Abrir Pasta %LOCALAPPDATA%\\Rafx",
            Action::OpenRafxFolder,
            BtnStyle::Normal,
            dpi,
        );

        y += prog_h + s(12);

        // Live Log Card
        let log_h = s(310);
        fill_round_card(
            dc,
            RECT { left: pad, top: y, right: pad + full_w, bottom: y + log_h },
            scale(12, dpi),
            colors::CARD_ALT,
            colors::BORDER,
            1,
        );
        draw_text(
            dc,
            "Log da Pré-compilação em Segundo Plano (Salvo em %LOCALAPPDATA%\\Rafx)",
            RECT { left: pad + s(14), top: y + s(8), right: pad + full_w - s(14), bottom: y + s(28) },
            12,
            600,
            colors::MINT,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            dpi,
            false,
        );
        let visible = st.logs.iter().rev().take(14).collect::<Vec<_>>();
        let mut ly = y + s(34);
        for line in visible.into_iter().rev() {
            draw_text(
                dc,
                line,
                RECT { left: pad + s(14), top: ly, right: pad + full_w - s(14), bottom: ly + s(18) },
                11,
                400,
                colors::LABEL,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
                dpi,
                true,
            );
            ly += s(19);
        }
        st.max_scroll = 0;
    }

    fn paint_downloads_tab(
        dc: windows_sys::Win32::Graphics::Gdi::HDC,
        client: RECT,
        st: &mut AppState,
        body_top: i32,
        dpi: i32,
    ) {
        let s = |v| scale(v, dpi);
        let pad = s(20);
        let full_w = (client.right - pad * 2).max(s(400));
        let gap = s(12);
        let half_w = (full_w - gap) / 2;
        let mut y = body_top;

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
                "Ativa Frame Generation 2x via AMD FSR 3 em placas AMD ou RTX 20/30 (~30 MB).",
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
            let cx = pad + (i as i32 % 2) * (half_w + gap);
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
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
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
                RECT { left: cx + s(14), top: cy + s(60), right: cx + s(190), bottom: cy + s(90) },
                btn_lbl,
                Action::DownloadSdk { label, cmd },
                btn_style(false, !installed),
                dpi,
            );
        }

        y += s(232);

        // Cache & %LOCALAPPDATA%\Rafx Card
        let cache_h = s(130);
        fill_round_card(
            dc,
            RECT { left: pad, top: y, right: pad + full_w, bottom: y + cache_h },
            scale(12, dpi),
            colors::CARD_ALT,
            colors::BORDER_GLOW,
            1,
        );
        let folder_line = format!("Pasta Oficial Rafx: {}", home_dir().display());
        draw_text(
            dc,
            &folder_line,
            RECT { left: pad + s(14), top: y + s(12), right: pad + full_w - s(14), bottom: y + s(34) },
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
            RECT { left: pad + s(14), top: y + s(40), right: pad + full_w - s(14), bottom: y + s(62) },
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
            RECT { left: pad + s(14), top: y + s(76), right: pad + s(210), bottom: y + s(110) },
            "Abrir Pasta %LOCALAPPDATA%\\Rafx",
            Action::OpenRafxFolder,
            BtnStyle::Normal,
            dpi,
        );
        draw_button(
            dc,
            st,
            RECT { left: pad + s(222), top: y + s(76), right: pad + s(430), bottom: y + s(110) },
            "Limpar Shaders / Pipelines",
            Action::ClearShaders,
            BtnStyle::Normal,
            dpi,
        );
        draw_button(
            dc,
            st,
            RECT { left: pad + s(442), top: y + s(76), right: pad + s(610), bottom: y + s(110) },
            "Atualizar Status",
            Action::RefreshStatus,
            BtnStyle::Normal,
            dpi,
        );

        let dl_y = y + cache_h + s(12);
        let dl_h = s(170);
        fill_round_card(
            dc,
            RECT { left: pad, top: dl_y, right: pad + full_w, bottom: dl_y + dl_h },
            scale(12, dpi),
            colors::CARD,
            colors::BORDER,
            1,
        );
        draw_text(
            dc,
            "Atividade & Logs Recentes (Downloads / Ações)",
            RECT { left: pad + s(14), top: dl_y + s(8), right: pad + full_w - s(14), bottom: dl_y + s(28) },
            12,
            600,
            colors::PINK,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            dpi,
            false,
        );
        let visible = st.logs.iter().rev().take(6).collect::<Vec<_>>();
        let mut ly = dl_y + s(32);
        for line in visible.into_iter().rev() {
            draw_text(
                dc,
                line,
                RECT { left: pad + s(14), top: ly, right: pad + full_w - s(14), bottom: ly + s(18) },
                11,
                400,
                colors::LABEL,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
                dpi,
                true,
            );
            ly += s(20);
        }
        st.max_scroll = 0;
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
            WM_MOUSEMOVE => {
                let p = pt();
                let changed = {
                    let mut guard = lock_state();
                    guard.as_mut().is_some_and(|st| {
                        let next = st.hits.iter().position(|h| rect_contains(h.rect, p));
                        let diff = st.hover != next;
                        st.hover = next;
                        diff
                    })
                };
                if changed {
                    // SAFETY: updates hover button feedback cleanly.
                    unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
                }
                return 0;
            }
            WM_LBUTTONUP => {
                let p = pt();
                let action = {
                    let guard = lock_state();
                    guard.as_ref().and_then(|st| {
                        st.hits.iter().find(|h| rect_contains(h.rect, p)).map(|h| h.action.clone())
                    })
                };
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
                let changed = {
                    let mut guard = lock_state();
                    guard.as_mut().is_some_and(|st| {
                        let prev = st.scroll_y;
                        let step = (delta / 120) * 32;
                        st.scroll_y = (st.scroll_y - step).clamp(0, st.max_scroll);
                        st.scroll_y != prev
                    })
                };
                if changed {
                    // SAFETY: repaints scrolled controls.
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

fn main() {
    #[cfg(windows)]
    ui::run();
}
