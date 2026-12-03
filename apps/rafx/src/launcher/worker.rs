//! Background hardware probing, native Windows file picking, and `rafx.exe` child runners.

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, mpsc};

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

pub fn notify(hwnd_raw: usize, tx: &mpsc::Sender<WorkerEvent>, ev: WorkerEvent) {
    let _ = tx.send(ev);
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

fn stream_child(
    mut child: Child,
    hwnd: usize,
    tx: &mpsc::Sender<WorkerEvent>,
    on_pid: impl Fn(Option<u32>),
) -> std::io::Result<bool> {
    on_pid(Some(child.id()));
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();

    let h_out = stdout.map(|out| {
        let tx = tx.clone();
        std::thread::spawn(move || {
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                notify(hwnd, &tx, WorkerEvent::OutputLine(strip_ansi(&line)));
            }
        })
    });
    let h_err = stderr.map(|err| {
        let tx = tx.clone();
        std::thread::spawn(move || {
            for line in BufReader::new(err).lines().map_while(Result::ok) {
                notify(hwnd, &tx, WorkerEvent::OutputLine(strip_ansi(&line)));
            }
        })
    });

    let status = child.wait();
    on_pid(None);
    if let Some(h) = h_out {
        let _ = h.join();
    }
    if let Some(h) = h_err {
        let _ = h.join();
    }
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
