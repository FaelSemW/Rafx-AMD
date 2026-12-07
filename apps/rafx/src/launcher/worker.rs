//! Background hardware probing, native Windows file picking, and `rafx.exe` child runners.

use std::io::{BufRead, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use super::model::{GAME_EXE, HardwareInfo, LauncherConfig};

pub const WM_WORKER_EVENT: u32 = 0x8000 + 42; // WM_APP + 42

#[derive(Clone, Debug)]
pub enum WorkerEvent {
    HardwareReady(HardwareInfo),
    GameFound(Option<PathBuf>),
    ImagePrepared,
    OutputLine(String),
    PrecompileFinished(Option<String>),
    DownloadFinished { label: String, error: Option<String> },
    GameFinished(Option<String>),
}

#[derive(Default)]
pub struct ActiveProcesses {
    precompile_pid: Mutex<Option<u32>>,
}

impl ActiveProcesses {
    pub fn set_precompile(&self, pid: Option<u32>) {
        *self.precompile_pid.lock().unwrap_or_else(|e| e.into_inner()) = pid;
    }

    pub fn kill_precompile(&self) {
        let pid = self.precompile_pid.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some(pid) = pid {
            kill_tree(pid);
        }
    }
}

pub fn kill_tree(pid: u32) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let _ = Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .status();
    }
    #[cfg(not(windows))]
    let _ = pid;
}

pub fn launcher_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn rafx_exe() -> Option<PathBuf> {
    if let Ok(self_exe) = std::env::current_exe()
        && self_exe.is_file()
    {
        return Some(self_exe);
    }
    let here = launcher_dir();
    let candidates = [
        here.join("rafx.exe"),
        here.join("target").join("release").join("rafx.exe"),
        here.join("target").join("debug").join("rafx.exe"),
        PathBuf::from("rafx.exe"),
    ];
    candidates.into_iter().find(|p| p.is_file())
}

pub fn detect_game_exe() -> Option<PathBuf> {
    let here = launcher_dir();
    let mut direct = vec![
        here.join(GAME_EXE),
        PathBuf::from(GAME_EXE),
    ];
    if let Some(parent) = here.parent() {
        direct.push(parent.join(GAME_EXE));
        if let Some(grand) = parent.parent() {
            direct.push(grand.join(GAME_EXE));
            if let Ok(rd) = std::fs::read_dir(grand) {
                for e in rd.flatten().take(32) {
                    if e.file_type().is_ok_and(|t| t.is_dir()) {
                        let cand = e.path().join(GAME_EXE);
                        if cand.is_file() {
                            return Some(cand);
                        }
                    }
                }
            }
        }
    }
    if let Ok(cfg) = rafx_core::Config::load()
        && let Some(dir) = cfg.game_dir
    {
        direct.push(dir.join(GAME_EXE));
    }
    for path in direct {
        if path.is_file() {
            return Some(path);
        }
    }
    scan_fixed_drives()
}

fn scan_fixed_drives() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDriveStringsW};
        const DRIVE_FIXED: u32 = 3;
        let mut buf = [0u16; 256];
        // SAFETY: passes aligned stack buffer of exact length.
        let len = unsafe { GetLogicalDriveStringsW(buf.len() as u32, buf.as_mut_ptr()) } as usize;
        if len == 0 || len > buf.len() {
            return None;
        }
        for drive in buf[..len].split(|&c| c == 0).filter(|s| !s.is_empty()) {
            let mut z: Vec<u16> = drive.to_vec();
            z.push(0);
            // SAFETY: null-terminated root drive string.
            if unsafe { GetDriveTypeW(z.as_ptr()) } != DRIVE_FIXED {
                continue;
            }
            let root = PathBuf::from(String::from_utf16_lossy(drive));
            for sub in [
                "",
                "Games",
                "Jogos",
                "XboxGames",
                "Program Files",
                "Program Files (x86)",
                "SteamLibrary\\steamapps\\common",
            ] {
                let base = if sub.is_empty() { root.clone() } else { root.join(sub) };
                if let Ok(entries) = std::fs::read_dir(&base) {
                    for e in entries.flatten().take(48) {
                        if e.file_type().is_ok_and(|t| t.is_dir()) {
                            let cand = e.path().join(GAME_EXE);
                            if cand.is_file() {
                                return Some(cand);
                            }
                            let content = e.path().join("Content").join(GAME_EXE);
                            if content.is_file() {
                                return Some(content);
                            }
                        }
                    }
                }
            }
        }
    }
    None
}

pub fn probe_hardware() -> HardwareInfo {
    let ram_gb = probe_ram_gb();
    let (adapter_name, vram_bytes) = probe_dxgi_adapter().unwrap_or_default();
    HardwareInfo { adapter_name, vram_bytes, ram_gb }
}

#[cfg(windows)]
fn probe_ram_gb() -> Option<u64> {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut status = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    // SAFETY: `status` is properly initialized with `dwLength`.
    (unsafe { GlobalMemoryStatusEx(&mut status) } != 0).then(|| status.ullTotalPhys.div_ceil(1 << 30))
}

#[cfg(not(windows))]
fn probe_ram_gb() -> Option<u64> {
    None
}

#[cfg(windows)]
fn probe_dxgi_adapter() -> Option<(String, u64)> {
    use windows::Win32::Graphics::Dxgi::{
        CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, IDXGIFactory1,
    };
    // SAFETY: plain DXGI adapter enumeration.
    let factory: IDXGIFactory1 = unsafe { CreateDXGIFactory1() }.ok()?;
    let mut best: Option<(String, u64)> = None;
    let mut idx = 0u32;
    loop {
        // SAFETY: enumerates adapter index cleanly until DXGI_ERROR_NOT_FOUND.
        let Ok(adapter) = (unsafe { factory.EnumAdapters1(idx) }) else {
            break;
        };
        idx += 1;
        // SAFETY: stack struct populated by DXGI adapter descriptor query.
        let Ok(desc) = (unsafe { adapter.GetDesc1() }) else {
            continue;
        };
        if (desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32) != 0 {
            continue;
        }
        let end = desc
            .Description
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(desc.Description.len());
        let name = String::from_utf16_lossy(&desc.Description[..end]);
        let vram = desc.DedicatedVideoMemory as u64;
        if best.as_ref().is_none_or(|(_, b)| vram > *b) {
            best = Some((name, vram));
        }
    }
    best
}

#[cfg(not(windows))]
fn probe_dxgi_adapter() -> Option<(String, u64)> {
    None
}

pub fn pick_game_exe_dialog(current: Option<&Path>) -> Option<PathBuf> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let init_dir = current
            .and_then(|p| p.parent())
            .filter(|d| d.is_dir())
            .map_or_else(String::new, |d| {
                d.to_string_lossy().replace('\'', "''")
            });
        let script = format!(
            "Add-Type -AssemblyName System.Windows.Forms; \
             $d = New-Object System.Windows.Forms.OpenFileDialog; \
             $d.Title = 'Selecione {GAME_EXE}'; \
             $d.Filter = '{GAME_EXE}|{GAME_EXE}|Executaveis (*.exe)|*.exe'; \
             if ('{init_dir}' -ne '') {{ $d.InitialDirectory = '{init_dir}'; }} \
             if ($d.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) {{ Write-Output $d.FileName }}"
        );
        let out = Command::new("powershell.exe")
            .args(["-NoProfile", "-STA", "-Command", &script])
            .stdin(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .ok()?;
        if out.status.success() {
            let text = String::from_utf8_lossy(&out.stdout).trim().to_owned();
            if !text.is_empty() {
                let p = PathBuf::from(&text);
                if p.is_file() {
                    return Some(p);
                }
            }
        }
    }
    #[cfg(not(windows))]
    let _ = current;
    None
}

pub fn open_folder(path: &Path) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let _ = std::fs::create_dir_all(path);
        let _ = Command::new("explorer.exe")
            .arg(path)
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
    }
    #[cfg(not(windows))]
    let _ = path;
}

fn post_wake(hwnd_raw: usize) {
    #[cfg(windows)]
    if hwnd_raw != 0 {
        use windows_sys::Win32::Foundation::HWND;
        use windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW;
        // SAFETY: `hwnd_raw` is our main launcher window handle; posting async wake message.
        unsafe {
            PostMessageW(hwnd_raw as HWND, WM_WORKER_EVENT, 0, 0);
        }
    }
    #[cfg(not(windows))]
    let _ = hwnd_raw;
}

pub fn notify(hwnd_raw: usize, tx: &mpsc::Sender<WorkerEvent>, ev: WorkerEvent) {
    let _ = tx.send(ev);
    post_wake(hwnd_raw);
}

/// Strips ANSI escape sequences (`ESC [ ...`, `ESC ] ...`) and carriage returns from child logs
/// so Win32 GDI `DrawTextW` never displays raw `[0m` / `[2m` fragments or box glyphs.
pub fn strip_ansi(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\x1b' => match chars.peek().copied() {
                Some('[') => {
                    chars.next();
                    for ch in chars.by_ref() {
                        if ('@'..='~').contains(&ch) {
                            break;
                        }
                    }
                }
                Some(']') => {
                    chars.next();
                    while let Some(ch) = chars.next() {
                        if ch == '\x07' {
                            break;
                        }
                        if ch == '\x1b' && chars.peek() == Some(&'\\') {
                            chars.next();
                            break;
                        }
                    }
                }
                Some(_) => {
                    chars.next();
                }
                None => {}
            },
            '\r' => {}
            _ => out.push(c),
        }
    }
    out
}

fn spawn_piped(exe: &Path, args: &[String], extra_env: &[(&str, &str)]) -> std::io::Result<Child> {
    let mut cmd = Command::new(exe);
    cmd.args(args)
        .env("NO_COLOR", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (k, v) in extra_env {
        cmd.env(k, v);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd.spawn()
}

fn open_session_log_writer(log_path: Option<&Path>, header: &[String]) -> Arc<Mutex<Option<BufWriter<std::fs::File>>>> {
    let writer = log_path.and_then(|path| {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        std::fs::File::create(path).ok().map(|f| {
            let mut w = BufWriter::new(f);
            for line in header {
                let _ = writeln!(w, "{line}");
            }
            let _ = writeln!(w, "=== LIVE OUTPUT START ===");
            let _ = w.flush();
            w
        })
    });
    Arc::new(Mutex::new(writer))
}

fn pump_child_stream<R: std::io::Read>(
    reader: R,
    hwnd: usize,
    tx: mpsc::Sender<WorkerEvent>,
    log_writer: Arc<Mutex<Option<BufWriter<std::fs::File>>>>,
    last_wake: Arc<Mutex<Instant>>,
) {
    for line in BufReader::new(reader).lines().map_while(Result::ok) {
        let clean = strip_ansi(&line);
        if let Some(w) = log_writer.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            let _ = writeln!(w, "{clean}");
            let _ = w.flush();
        }
        let _ = tx.send(WorkerEvent::OutputLine(clean));
        let should_wake = {
            let mut last = last_wake.lock().unwrap_or_else(|e| e.into_inner());
            if last.elapsed() >= Duration::from_millis(50) {
                *last = Instant::now();
                true
            } else {
                false
            }
        };
        if should_wake {
            post_wake(hwnd);
        }
    }
}

fn stream_child(
    child: Child,
    hwnd: usize,
    tx: &mpsc::Sender<WorkerEvent>,
    on_pid: impl Fn(Option<u32>),
) -> std::io::Result<bool> {
    stream_child_logged(child, hwnd, tx, on_pid, None, &[])
}

fn stream_child_logged(
    mut child: Child,
    hwnd: usize,
    tx: &mpsc::Sender<WorkerEvent>,
    on_pid: impl Fn(Option<u32>),
    log_path: Option<&Path>,
    header: &[String],
) -> std::io::Result<bool> {
    let started = Instant::now();
    on_pid(Some(child.id()));
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let log_writer = open_session_log_writer(log_path, header);
    let last_wake = Arc::new(Mutex::new(Instant::now()));

    let h_out = stdout.map(|out| {
        let tx = tx.clone();
        let lw = Arc::clone(&log_writer);
        let wake = Arc::clone(&last_wake);
        std::thread::spawn(move || pump_child_stream(out, hwnd, tx, lw, wake))
    });
    let h_err = stderr.map(|err| {
        let tx = tx.clone();
        let lw = Arc::clone(&log_writer);
        let wake = Arc::clone(&last_wake);
        std::thread::spawn(move || pump_child_stream(err, hwnd, tx, lw, wake))
    });

    let status = child.wait();
    on_pid(None);
    if let Some(h) = h_out {
        let _ = h.join();
    }
    if let Some(h) = h_err {
        let _ = h.join();
    }
    if let Some(w) = log_writer.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        let desc = match &status {
            Ok(s) => format!("{s}"),
            Err(e) => format!("wait_err={e}"),
        };
        let _ = writeln!(w, "=== LIVE OUTPUT END status={desc} elapsed={:.1}s ===", started.elapsed().as_secs_f32());
        let _ = w.flush();
    }
    post_wake(hwnd);
    status.map(|s| s.success())
}

pub fn spawn_full_precompile(
    cfg: LauncherConfig,
    procs: Arc<ActiveProcesses>,
    hwnd: usize,
    tx: mpsc::Sender<WorkerEvent>,
) {
    std::thread::spawn(move || {
        let Some(runner) = rafx_exe() else {
            notify(
                hwnd,
                &tx,
                WorkerEvent::PrecompileFinished(Some(
                    "Não foi possível localizar o executável rafx.exe.".to_owned(),
                )),
            );
            return;
        };
        let Some(prepare_args) = cfg.build_prepare_image_args() else {
            notify(
                hwnd,
                &tx,
                WorkerEvent::PrecompileFinished(Some(
                    "Selecione o executável do jogo (game_scarlett_master.exe) primeiro.".to_owned(),
                )),
            );
            return;
        };
        let Some(preload_args) = cfg.build_preload_args() else {
            notify(
                hwnd,
                &tx,
                WorkerEvent::PrecompileFinished(Some("Pasta do jogo inválida.".to_owned())),
            );
            return;
        };

        notify(
            hwnd,
            &tx,
            WorkerEvent::OutputLine("Iniciando tradução da imagem do jogo (sem abrir janela)...".to_owned()),
        );
        match spawn_piped(&runner, &prepare_args, &[]) {
            Ok(child) => {
                let ok = stream_child(child, hwnd, &tx, |pid| procs.set_precompile(pid));
                if !matches!(ok, Ok(true)) {
                    notify(
                        hwnd,
                        &tx,
                        WorkerEvent::PrecompileFinished(Some(
                            "Falha ou cancelamento ao preparar imagem do jogo.".to_owned(),
                        )),
                    );
                    return;
                }
            }
            Err(e) => {
                notify(
                    hwnd,
                    &tx,
                    WorkerEvent::PrecompileFinished(Some(format!("Erro ao executar rafx.exe: {e}"))),
                );
                return;
            }
        }

        notify(hwnd, &tx, WorkerEvent::ImagePrepared);
        notify(
            hwnd,
            &tx,
            WorkerEvent::OutputLine("Pré-compilando todos os shaders e pipelines para %LOCALAPPDATA%\\Rafx...".to_owned()),
        );

        match spawn_piped(&runner, &preload_args, &[("RAFX_PIPELINE_BOOK", "1")]) {
            Ok(child) => match stream_child(child, hwnd, &tx, |pid| procs.set_precompile(pid)) {
                Ok(true) => notify(hwnd, &tx, WorkerEvent::PrecompileFinished(None)),
                Ok(false) => notify(
                    hwnd,
                    &tx,
                    WorkerEvent::PrecompileFinished(Some(
                        "Pré-compilação cancelada ou encerrada com erro.".to_owned(),
                    )),
                ),
                Err(e) => notify(
                    hwnd,
                    &tx,
                    WorkerEvent::PrecompileFinished(Some(format!("Erro ao aguardar preload: {e}"))),
                ),
            },
            Err(e) => notify(
                hwnd,
                &tx,
                WorkerEvent::PrecompileFinished(Some(format!("Erro ao iniciar preload: {e}"))),
            ),
        }
    });
}

pub fn spawn_rafx_command(
    label: String,
    args: Vec<String>,
    hwnd: usize,
    tx: mpsc::Sender<WorkerEvent>,
    is_game: bool,
) {
    std::thread::spawn(move || {
        let Some(runner) = rafx_exe() else {
            let msg = Some("Não foi possível localizar o executável rafx.exe.".to_owned());
            if is_game {
                notify(hwnd, &tx, WorkerEvent::GameFinished(msg));
            } else {
                notify(hwnd, &tx, WorkerEvent::DownloadFinished { label, error: msg });
            }
            return;
        };
        let mut cmd = Command::new(&runner);
        cmd.args(&args)
            .env("NO_COLOR", "1")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if is_game && let Some(dir) = runner.parent() {
            cmd.current_dir(dir);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        match cmd.spawn() {
            Ok(child) => {
                let res = stream_child(child, hwnd, &tx, |_| {});
                let error = match res {
                    Ok(true) => None,
                    Ok(false) => Some(format!("{label} finalizou com erro (ver log abaixo).")),
                    Err(e) => Some(format!("Falha ao aguardar {label}: {e}")),
                };
                if is_game {
                    notify(hwnd, &tx, WorkerEvent::GameFinished(error));
                } else {
                    notify(hwnd, &tx, WorkerEvent::DownloadFinished { label, error });
                }
            }
            Err(e) => {
                let msg = Some(format!("Erro ao iniciar {label}: {e}"));
                if is_game {
                    notify(hwnd, &tx, WorkerEvent::GameFinished(msg));
                } else {
                    notify(hwnd, &tx, WorkerEvent::DownloadFinished { label, error: msg });
                }
            }
        }
    });
}

fn spawn_piped_in(
    exe: &Path,
    args: &[String],
    cwd: Option<&Path>,
    extra_env: &[(String, String)],
) -> std::io::Result<Child> {
    let mut cmd = Command::new(exe);
    for (k, _) in std::env::vars_os() {
        let s = k.to_string_lossy();
        if s.starts_with("RAFXBETA_") || s.starts_with("LARP_") {
            cmd.env_remove(&k);
        }
    }
    cmd.args(args)
        .env("NO_COLOR", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(dir) = cwd {
        cmd.current_dir(dir);
    }
    for (k, v) in extra_env {
        cmd.env(k, v);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd.spawn()
}

fn finish_beta_session(
    hwnd: usize,
    tx: &mpsc::Sender<WorkerEvent>,
    preload_label: Option<String>,
    error: Option<String>,
) {
    match preload_label {
        Some(label) => notify(hwnd, tx, WorkerEvent::DownloadFinished { label, error }),
        None => notify(hwnd, tx, WorkerEvent::GameFinished(error)),
    }
}

/// Runs `rafxbeta.exe` (`play` or `preload_label` with `RAFXBETA_PRELOAD=1`) inside
/// `%LOCALAPPDATA%\RafxBeta`, persisting full session logs in `%LOCALAPPDATA%\RafxBeta\logs\`.
pub fn spawn_beta_launch(
    args: Vec<String>,
    mut extra_env: Vec<(String, String)>,
    auto_nv_heap_mb: Option<u32>,
    is_nvidia: bool,
    preload_label: Option<String>,
    hwnd: usize,
    tx: mpsc::Sender<WorkerEvent>,
) {
    std::thread::spawn(move || {
        let finish_err = |msg: String| {
            super::beta::append_beta_launcher_log(&[format!("ERROR: {msg}")]);
            finish_beta_session(hwnd, &tx, preload_label.clone(), Some(msg));
        };

        let beta_exe = match super::beta::sync_beta_runtime(&launcher_dir()) {
            Ok(p) => p,
            Err(why) => {
                finish_err(why);
                return;
            }
        };

        let prefix = if preload_label.is_some() { "preload" } else { "play" };
        let log_path = super::beta::create_beta_session_log_path(prefix);
        let cache_before = super::beta::beta_cache_file_count();
        let nv_before = super::beta::query_beta_nv_profile_report(&beta_exe);

        let mut header = vec![
            format!("=== RafxBeta ({prefix}) session log ==="),
            format!("exe: {}", beta_exe.display()),
            format!("args: {}", args.join(" ")),
            format!("cache_files_before: {cache_before}"),
            format!("nv_profile_before: {nv_before}"),
        ];
        super::beta::append_beta_launcher_log(&[
            format!("START {prefix}: log={} cache_files={cache_before}", log_path.display()),
            format!("NV_BEFORE {nv_before}"),
        ]);

        #[cfg(windows)]
        if let Some(mb) = auto_nv_heap_mb {
            let msg = format!(
                "=== GPU NVIDIA detectada com Shader Heap padrão (512 MiB) — aplicando `rafxbeta.exe nv-profile --mb {mb}` (confirme o UAC se solicitado)... ==="
            );
            notify(hwnd, &tx, WorkerEvent::OutputLine(msg.clone()));
            match super::beta::run_elevated_nv_profile(&beta_exe, mb) {
                Ok((Some(applied), report)) => {
                    let ok_line = format!(
                        "NVIDIA Shader Heap configurado para {applied} MiB (RafxBeta (shader heap)) ✓ [{report}]"
                    );
                    header.push(ok_line.clone());
                    super::beta::append_beta_launcher_log(&[ok_line.clone()]);
                    notify(hwnd, &tx, WorkerEvent::OutputLine(ok_line));
                }
                Ok((None, report)) => {
                    let line = format!("nv-profile --mb {mb} sem valor retornado: {report}");
                    header.push(line.clone());
                    super::beta::append_beta_launcher_log(&[line]);
                }
                Err(why) => {
                    let warn = format!(
                        "Aviso: nv-profile --mb {mb} não foi aplicado ({why}); iniciando mesmo assim com Series S + Stream Budget 2500."
                    );
                    header.push(warn.clone());
                    super::beta::append_beta_launcher_log(&[warn.clone()]);
                    notify(hwnd, &tx, WorkerEvent::OutputLine(warn));
                }
            }
        }
        #[cfg(not(windows))]
        let _ = auto_nv_heap_mb;

        let d3d12_core = super::beta::beta_bin_dir().join("D3D12").join("D3D12Core.dll");
        if !d3d12_core.is_file() {
            notify(
                hwnd,
                &tx,
                WorkerEvent::OutputLine(
                    "=== Agility SDK 1.620.2 ausente em %LOCALAPPDATA%\\RafxBeta\\bin\\D3D12 — baixando da Microsoft (~22 MB)... ==="
                        .to_owned(),
                ),
            );
            let Some(runner) = rafx_exe() else {
                finish_err("Não foi possível localizar rafx.exe para baixar o Agility SDK 1.620.2.".to_owned());
                return;
            };
            match spawn_piped(&runner, &["beta-sdk".to_owned(), "d3d12".to_owned()], &[]) {
                Ok(child) => match stream_child(child, hwnd, &tx, |_| {}) {
                    Ok(true) => {}
                    Ok(false) => {
                        finish_err("Falha ao baixar Agility SDK 1.620.2 para RafxBeta (ver log).".to_owned());
                        return;
                    }
                    Err(e) => {
                        finish_err(format!("Erro ao aguardar download do Agility SDK 1.620.2: {e}"));
                        return;
                    }
                },
                Err(e) => {
                    finish_err(format!("Erro ao iniciar download do Agility SDK 1.620.2: {e}"));
                    return;
                }
            }
        }

        let beta_home = super::beta::beta_home_dir();
        if is_nvidia
            && super::beta::find_beta_dlss_dir(&beta_home).is_none()
            && !beta_home.join(".dlss-auto-done").is_file()
            && let Some(runner) = rafx_exe()
        {
            notify(
                hwnd,
                &tx,
                WorkerEvent::OutputLine(
                    "=== GPU NVIDIA detectada e DLSS ainda ausente em RafxBeta — tentando baixar NVIDIA DLSS (~70 MB, uma vez)... ==="
                        .to_owned(),
                ),
            );
            let _ = std::fs::write(beta_home.join(".dlss-auto-done"), b"1");
            if let Ok(child) = spawn_piped(&runner, &["beta-sdk".to_owned(), "dlss".to_owned()], &[]) {
                let _ = stream_child(child, hwnd, &tx, |_| {});
            }
            if let Some(dlss_dir) = super::beta::find_beta_dlss_dir(&beta_home) {
                extra_env.retain(|(k, _)| k != "RAFXBETA_DLSS_PATH");
                extra_env.push(("RAFXBETA_DLSS_PATH".to_owned(), dlss_dir.to_string_lossy().into_owned()));
            }
        }

        let d3d12_bytes = std::fs::metadata(&d3d12_core).map_or(0, |m| m.len());
        header.push(format!("d3d12core: {} ({d3d12_bytes} bytes)", d3d12_core.display()));
        for (k, v) in &extra_env {
            if k.starts_with("RAFXBETA_") {
                header.push(format!("env {k}={v}"));
            }
        }

        let log_banner = format!("Log completo em disco: {}", log_path.display());
        notify(hwnd, &tx, WorkerEvent::OutputLine(log_banner.clone()));
        super::beta::append_beta_launcher_log(&[log_banner]);

        match spawn_piped_in(&beta_exe, &args, Some(&beta_home), &extra_env) {
            Ok(child) => {
                let ok = stream_child_logged(child, hwnd, &tx, |_| {}, Some(&log_path), &header);
                let cache_after = super::beta::beta_cache_file_count();
                let error = match ok {
                    Ok(true) => None,
                    Ok(false) => Some(format!(
                        "RafxBeta ({prefix}) finalizou com erro (log salvo em {}).",
                        log_path.display()
                    )),
                    Err(e) => Some(format!("Falha ao aguardar RafxBeta: {e}")),
                };
                super::beta::append_beta_launcher_log(&[format!(
                    "END {prefix}: ok={} cache_before={cache_before} cache_after={cache_after} log={}",
                    error.is_none(),
                    log_path.display()
                )]);
                notify(
                    hwnd,
                    &tx,
                    WorkerEvent::OutputLine(format!(
                        "Cache RafxBeta: {cache_before} -> {cache_after} arquivos | Log: {}",
                        log_path.display()
                    )),
                );
                finish_beta_session(hwnd, &tx, preload_label, error);
            }
            Err(e) => finish_err(format!("Erro ao iniciar RafxBeta: {e}")),
        }
    });
}

/// Applies `rafxbeta.exe nv-profile --mb <mb>` with UAC Administrator elevation and records full output in logs.
pub fn spawn_beta_nv_profile(mb: u32, hwnd: usize, tx: mpsc::Sender<WorkerEvent>) {
    let label = format!("Beta NVIDIA Shader Heap ({mb} MB)");
    std::thread::spawn(move || {
        let beta_exe = match super::beta::sync_beta_runtime(&launcher_dir()) {
            Ok(p) => p,
            Err(why) => {
                super::beta::append_beta_launcher_log(&[format!("nv-profile sync err: {why}")]);
                notify(
                    hwnd,
                    &tx,
                    WorkerEvent::DownloadFinished { label, error: Some(why) },
                );
                return;
            }
        };
        #[cfg(windows)]
        {
            match super::beta::run_elevated_nv_profile(&beta_exe, mb) {
                Ok((Some(applied), report)) => {
                    let msg = format!(
                        "NVIDIA Profile 'RafxBeta (shader heap)' aplicado: {applied} MiB (0x001ABC0F) ✓"
                    );
                    super::beta::append_beta_launcher_log(&[
                        format!("nv-profile --mb {mb} OK: {applied} MiB"),
                        format!("nv-profile report: {report}"),
                    ]);
                    notify(hwnd, &tx, WorkerEvent::OutputLine(msg));
                    notify(hwnd, &tx, WorkerEvent::OutputLine(format!("Detalhes NVAPI: {report}")));
                    notify(hwnd, &tx, WorkerEvent::DownloadFinished { label, error: None });
                }
                Ok((None, report)) => {
                    super::beta::append_beta_launcher_log(&[format!("nv-profile --mb {mb} empty: {report}")]);
                    notify(hwnd, &tx, WorkerEvent::OutputLine(report));
                    notify(
                        hwnd,
                        &tx,
                        WorkerEvent::DownloadFinished {
                            label,
                            error: Some("Driver NVIDIA não retornou o novo valor de shader heap.".to_owned()),
                        },
                    );
                }
                Err(why) => {
                    super::beta::append_beta_launcher_log(&[format!("nv-profile --mb {mb} FAIL: {why}")]);
                    notify(hwnd, &tx, WorkerEvent::OutputLine(why.clone()));
                    notify(
                        hwnd,
                        &tx,
                        WorkerEvent::DownloadFinished { label, error: Some(why) },
                    );
                }
            }
        }
        #[cfg(not(windows))]
        notify(
            hwnd,
            &tx,
            WorkerEvent::DownloadFinished {
                label,
                error: Some("nv-profile só está disponível no Windows.".to_owned()),
            },
        );
    });
}

/// Runs a `rafxbeta.exe` utility command (e.g., `zip-logs`) inside `%LOCALAPPDATA%\RafxBeta`.
pub fn spawn_beta_tool(
    label: String,
    args: Vec<String>,
    extra_env: Vec<(String, String)>,
    hwnd: usize,
    tx: mpsc::Sender<WorkerEvent>,
) {
    std::thread::spawn(move || {
        let beta_exe = match super::beta::sync_beta_runtime(&launcher_dir()) {
            Ok(p) => p,
            Err(why) => {
                notify(
                    hwnd,
                    &tx,
                    WorkerEvent::DownloadFinished { label, error: Some(why) },
                );
                return;
            }
        };
        let beta_home = super::beta::beta_home_dir();
        match spawn_piped_in(&beta_exe, &args, Some(&beta_home), &extra_env) {
            Ok(child) => {
                let error = match stream_child(child, hwnd, &tx, |_| {}) {
                    Ok(true) => None,
                    Ok(false) => Some(format!("{label} finalizou com erro (ver log abaixo).")),
                    Err(e) => Some(format!("Falha ao aguardar {label}: {e}")),
                };
                super::beta::append_beta_launcher_log(&[format!(
                    "TOOL {} ok={}",
                    args.join(" "),
                    error.is_none()
                )]);
                notify(hwnd, &tx, WorkerEvent::DownloadFinished { label, error });
            }
            Err(e) => {
                let msg = format!("Erro ao iniciar {label}: {e}");
                notify(
                    hwnd,
                    &tx,
                    WorkerEvent::DownloadFinished {
                        label,
                        error: Some(msg),
                    },
                );
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::strip_ansi;

    #[test]
    fn strip_ansi_removes_sgr_and_carriage_returns() {
        assert_eq!(
            strip_ansi("\x1b[2m2026-12-03\x1b[0m \x1b[32mINFO\x1b[0m shaders\r"),
            "2026-12-03 INFO shaders"
        );
        assert_eq!(strip_ansi("plain text line"), "plain text line");
    }
}
