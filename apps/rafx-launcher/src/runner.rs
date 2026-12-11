//! Running the Rafx runtime: the title itself, the shader precompiler, and
//! the elevated NVIDIA profile step.

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::Instant;

use crate::settings::{Settings, Upscaler, UpscalerScale, game_dir};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunKind {
    Play,
    Precompile,
}

impl RunKind {
    pub fn label(self) -> &'static str {
        match self {
            RunKind::Play => "Jogo aberto",
            RunKind::Precompile => "Pré-compilando shaders",
        }
    }
}

/// What the runtime last said about pipeline compilation.
#[derive(Debug, Clone, Copy, Default)]
pub struct Progress {
    pub made: u64,
    pub loaded: u64,
    pub pending: u64,
    pub done: bool,
}

impl Progress {
    /// 0 to 1; while the runtime still queues pipelines the made share of
    /// everything it touched is shown (never a full bar before `done`).
    pub fn fraction(&self) -> f32 {
        if self.done {
            return 1.0;
        }
        let total = self.made + self.pending;
        if total == 0 {
            return 0.0;
        }
        ((self.made as f64 / total as f64) as f32).min(0.99)
    }

    /// Reads one line of the runtime's machine-readable progress report,
    /// wherever in the line it sits (the log puts its own prefix before it).
    fn parse(line: &str) -> Option<Progress> {
        const MARKER: &str = "RAFXPIPELINE ";
        let at = line.find(MARKER)?;
        let rest = line[at + MARKER.len()..].trim();
        if rest.starts_with("done") {
            return Some(Progress { done: true, ..Progress::default() });
        }
        let mut progress = Progress::default();
        for field in rest.split_whitespace() {
            let Some((key, value)) = field.split_once('=') else { continue };
            let Ok(value) = value.parse::<u64>() else { continue };
            match key {
                "made" => progress.made = value,
                "loaded" => progress.loaded = value,
                "pending" => progress.pending = value,
                _ => {}
            }
        }
        Some(progress)
    }
}

pub struct Runner {
    pub kind: RunKind,
    child: Child,
    lines: Receiver<String>,
    pub progress: Progress,
    pub exit: Option<ExitStatus>,
    pub started: Instant,
    pub last_output: Instant,
    /// The run's log in `RafxVictory\logs`, when it could be opened.
    log_file: Option<std::fs::File>,
}

impl Runner {
    fn spawn(kind: RunKind, mut command: Command) -> std::io::Result<Runner> {
        command.stdout(Stdio::piped()).stderr(Stdio::piped()).stdin(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = command.spawn()?;
        let log_file = open_log();
        let (tx, lines) = channel();
        if let Some(out) = child.stdout.take() {
            let tx = tx.clone();
            std::thread::spawn(move || {
                for line in BufReader::new(out).lines().map_while(Result::ok) {
                    let _ = tx.send(line);
                }
            });
        }
        if let Some(err) = child.stderr.take() {
            std::thread::spawn(move || {
                for line in BufReader::new(err).lines().map_while(Result::ok) {
                    let _ = tx.send(line);
                }
            });
        }
        Ok(Runner {
            kind,
            child,
            lines,
            progress: Progress::default(),
            exit: None,
            started: Instant::now(),
            last_output: Instant::now(),
            log_file,
        })
    }

    /// Opens the title with the chosen console and input.
    pub fn play(game: &Path, settings: &Settings, amd: bool) -> std::io::Result<Runner> {
        let mut command = Command::new(runtime_for(amd));
        command
            .arg("run")
            .arg(game)
            .arg("--execute")
            .arg("--console")
            .arg(settings.console.flag())
            .env("RAFX_GAME_DIR", game_dir(game))
            .env("RAFX_CACHE_DIR", crate::settings::base_dir().join("cache-amd"))
            .env("RAFX_FRAME_GENERATION", "off")
            .env("RAFX_CONTROLS", settings.input.controls())
            .env("RAFX_PROMPTS", settings.input.prompts())
            // The crash log asked for it: on a device removal it names the
            // command each list stopped at and the faulting GPU address.
            .env("RAFX_D3D12_DRED", "1")
            .env("RAFX_DISPLAY_MODE", "borderless");
        let start = &settings.start;
        if let Some(value) = start.fps.value() {
            command.env("RAFX_FRAME_RATE", value);
        }
        if let Some(value) = start.resolution.value() {
            command.env("RAFX_RESOLUTION", value);
        }
        let (upscaler, scale) = match (amd, start.upscaler, start.scale) {
            (true, Upscaler::Title | Upscaler::Dlss, _) if crate::deps::fsr_present() => {
                (Upscaler::Fsr, UpscalerScale::Performance)
            }
            (true, Upscaler::Dlss, _) => (Upscaler::Title, UpscalerScale::Auto),
            (false, Upscaler::Title, _) if crate::deps::dlss_present() => {
                (Upscaler::Dlss, UpscalerScale::Quality)
            }
            (_, upscaler, scale) => (upscaler, scale),
        };
        if let Some(value) = upscaler.value() {
            command.env("RAFX_UPSCALER", value);
        }
        if let Some(value) = scale.value() {
            command.env("RAFX_UPSCALER_SCALE", value);
        }
        if start.stream_budget > 0 {
            command.arg("--stream-budget").arg(start.stream_budget.to_string());
        }
        if let Some(value) = settings.compile_threads.value() {
            command.env("RAFX_PRELOAD_THREADS", value);
        }
        if let Some(value) = settings.record_threads.value() {
            command.env("RAFX_SUBRENDER_WORKERS", value);
        }
        if crate::deps::fsr_present() {
            command.env("RAFX_FSR_PATH", crate::deps::fsr_dir());
        }
        if crate::deps::dlss_present() {
            command.env("RAFX_DLSS_PATH", crate::deps::dlss_dir());
        }
        if settings.view_heap_uncapped {
            command.env("RAFX_VIEW_HEAP", "uncapped");
        }
        if amd {
            if settings.amd_antilag {
                command.env("RAFX_ANTILAG2", "1");
            }
        }
        Self::spawn(RunKind::Play, command)
    }

    /// Compiles the title's pipelines with the window hidden, so the cache is
    /// warm before the first real launch.
    pub fn precompile(game: &Path, settings: &Settings, amd: bool) -> std::io::Result<Runner> {
        let mut command = Command::new(runtime_for(amd));
        command
            .arg("precompile")
            .arg(game)
            .arg("--console")
            .arg(settings.console.flag())
            .env("RAFX_GAME_DIR", game_dir(game))
            .env("RAFX_CACHE_DIR", crate::settings::base_dir().join("cache-amd"))
            .env("RAFX_FRAME_GENERATION", "off")
            .env("RAFX_WINDOW_HIDDEN", "1");
        if let Some(value) = settings.compile_threads.value() {
            command.env("RAFX_PRELOAD_THREADS", value);
        }
        Self::spawn(RunKind::Precompile, command)
    }

    /// Reads everything the runtime said since the last poll: the new log
    /// lines and, once it ended, its exit code.
    pub fn poll(&mut self) -> (Vec<String>, Option<i32>) {
        let mut lines = Vec::new();
        while let Ok(line) = self.lines.try_recv() {
            self.last_output = Instant::now();
            if let Some(progress) = Progress::parse(&line) {
                self.progress = progress;
            } else {
                if let Some(file) = &mut self.log_file {
                    use std::io::Write as _;
                    let _ = writeln!(file, "{line}");
                }
                lines.push(line);
            }
        }
        if self.exit.is_none() {
            if let Ok(Some(status)) = self.child.try_wait() {
                self.exit = Some(status);
            }
        }
        (lines, self.exit.as_ref().map(|status| status.code().unwrap_or(-1)))
    }

    pub fn elapsed(&self) -> std::time::Duration {
        self.started.elapsed()
    }

    pub fn kill(&mut self) {
        let _ = self.child.kill();
    }
}

/// The Rafx runtime beside the launcher: the one this launcher carries and
/// unpacked, then next to it, then in `bin\` above it, then whatever the PATH
/// knows.
pub fn rafx_exe() -> PathBuf {
    runtime_for(true)
}

fn runtime_for(amd: bool) -> PathBuf {
    let name = if amd { "rafx-amd.exe" } else { "rafx-nvidia.exe" };
    if let Some(exe) = crate::bundle::runtime(name).or_else(|| crate::bundle::runtime("rafx.exe")) {
        return exe;
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let beside = dir.join("rafx.exe");
            if beside.is_file() {
                return beside;
            }
            let bin = dir.parent().map(|p| p.join("bin").join("rafx.exe"));
            if let Some(bin) = bin {
                if bin.is_file() {
                    return bin;
                }
            }
        }
    }
    PathBuf::from("rafx.exe")
}

/// The shader heap this card should have, in MiB: the package docs give 1024
/// for cards of 10 GB or less and 2048 for larger ones.
pub fn recommended_heap_mb(vram_mb: u64) -> u32 {
    if vram_mb > 0 && vram_mb <= 10 * 1024 { 1024 } else { 2048 }
}

/// Reads the heap (MiB) out of what `rafx nv-profile` prints: a row with
/// `shader heap 1024 MiB (0x...)`, or `shader heap not set (the driver's
/// 512 MiB)`, which is the driver's 512. `None` when there is no such row
/// (no NVIDIA driver, lookup failed): unknown, not 512.
pub fn parse_heap_status(text: &str) -> Option<u32> {
    const KEY: &str = "shader heap ";
    for line in text.lines() {
        let Some(at) = line.find(KEY) else { continue };
        let rest = line[at + KEY.len()..].trim_start();
        if rest.starts_with("not set") {
            return Some(512);
        }
        let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
        if let Ok(mb) = digits.parse::<u32>() {
            if mb > 0 && rest[digits.len()..].trim_start().starts_with("MiB") {
                return Some(mb);
            }
        }
    }
    None
}

/// The shader heap the driver gives `rafx.exe` now (no administrator
/// needed). Blocks while the runtime runs: call it off the UI thread.
pub fn nv_heap_status() -> Option<u32> {
    let mut command = Command::new(rafx_exe());
    command.arg("nv-profile").stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let out = command.output().ok()?;
    parse_heap_status(&String::from_utf8_lossy(&out.stdout))
}

#[cfg(test)]
mod heap_tests {
    use super::{parse_heap_status, recommended_heap_mb};

    #[test]
    fn heap_row_is_read_in_mib() {
        let set = "rafx.exe: profile \"Rafx (shader heap)\", matched application \"rafx.exe\" (lookup \"x\"), shader heap 1024 MiB (0x40000000)";
        assert_eq!(parse_heap_status(set), Some(1024));
        let unset = "rafx.exe: in no profile, shader heap not set (the driver's 512 MiB); lookup \"x\"";
        assert_eq!(parse_heap_status(unset), Some(512));
        assert_eq!(parse_heap_status("nothing here"), None);
        assert_eq!(parse_heap_status(""), None);
    }

    #[test]
    fn recommended_heap_follows_vram() {
        assert_eq!(recommended_heap_mb(0), 2048);
        assert_eq!(recommended_heap_mb(8 * 1024), 1024);
        assert_eq!(recommended_heap_mb(10 * 1024), 1024);
        assert_eq!(recommended_heap_mb(12 * 1024), 2048);
    }
}

/// How an NVIDIA profile request ended.
#[derive(Debug)]
pub enum ProfileEvent {
    /// The elevated runtime ran and left with this code (0: applied).
    Done(u32),
    /// The user said no to the administrator prompt.
    Cancelled,
    Failed(String),
}

/// Asks for the NVIDIA shader heap in an elevated runtime. The request is
/// waited on in a thread of its own: the UAC prompt must not hold the UI.
pub fn nv_profile(heap_mb: u32, extra_exe: Option<String>, tx: std::sync::mpsc::Sender<ProfileEvent>) {
    std::thread::spawn(move || {
        let _ = tx.send(elevate_nv_profile(heap_mb, extra_exe));
    });
}

#[cfg(windows)]
fn elevate_nv_profile(heap_mb: u32, extra_exe: Option<String>) -> ProfileEvent {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{GetExitCodeProcess, INFINITE, WaitForSingleObject};
    use windows::Win32::UI::Shell::{SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW};
    use windows::core::PCWSTR;

    let wide = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
    let verb = wide("runas");
    let file = wide(&rafx_exe().to_string_lossy());
    let params = match extra_exe {
        Some(exe) => format!("nv-profile --mb {heap_mb} --exe \"{exe}\""),
        None => format!("nv-profile --mb {heap_mb}"),
    };
    let params = wide(&params);
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS,
        lpVerb: PCWSTR(verb.as_ptr()),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(params.as_ptr()),
        // SW_HIDE: the elevated step gets no console window.
        nShow: 0,
        ..Default::default()
    };
    // SAFETY: `info` is fully initialized and the strings live until it returns.
    if let Err(e) = unsafe { ShellExecuteExW(&mut info) } {
        let code = e.code().0 as u32;
        // ERROR_CANCELLED: the user said no to the UAC prompt.
        if code == 0x8007_04C7 {
            return ProfileEvent::Cancelled;
        }
        return ProfileEvent::Failed(format!("o pedido de administrador não abriu (0x{code:08X})"));
    }
    if info.hProcess.is_invalid() {
        return ProfileEvent::Failed("sem processo para acompanhar".to_owned());
    }
    // SAFETY: a process handle this call owns until it is closed here.
    unsafe {
        WaitForSingleObject(info.hProcess, INFINITE);
        let mut code = 0u32;
        let _ = GetExitCodeProcess(info.hProcess, &mut code);
        let _ = CloseHandle(info.hProcess);
        ProfileEvent::Done(code)
    }
}

#[cfg(not(windows))]
fn elevate_nv_profile(_heap_mb: u32, _extra_exe: Option<String>) -> ProfileEvent {
    ProfileEvent::Failed("O perfil NVIDIA só existe no Windows.".to_owned())
}

/// Opens `RafxVictory\logs\play-amd.log` for this run, with a dated header.
fn open_log() -> Option<std::fs::File> {
    use std::io::Write as _;
    let path = crate::settings::base_dir().join("logs").join("play-amd.log");
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let mut file = std::fs::OpenOptions::new().create(true).append(true).open(path).ok()?;
    let _ = writeln!(file, "==== Rafx, {} ====", stamp());
    Some(file)
}

/// The time now, as `YYYY-MM-DD HH:MM:SS UTC`.
fn stamp() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    stamp_at(secs)
}

/// [`stamp`] of Unix `secs`.
fn stamp_at(secs: u64) -> String {
    let (days, rem) = (secs / 86_400, secs % 86_400);
    // Howard Hinnant's civil_from_days.
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02} UTC", rem / 3600, rem % 3600 / 60, rem % 60)
}

#[cfg(test)]
mod tests {
    use super::stamp_at;

    #[test]
    fn the_stamp_is_the_date_of_the_seconds() {
        assert_eq!(stamp_at(0), "1970-01-01 00:00:00 UTC");
        assert_eq!(stamp_at(86_400 + 3_661), "1970-01-02 01:01:01 UTC");
        assert_eq!(stamp_at(1_000_000_000), "2001-09-09 01:46:40 UTC");
    }
}
