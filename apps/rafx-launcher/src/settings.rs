//! What the launcher remembers between runs, in
//! `%LOCALAPPDATA%\RafxVictory\launcher.json`.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// The console the title believes it runs on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Console {
    SeriesS,
    SeriesX,
}

impl Console {
    pub fn flag(self) -> &'static str {
        match self {
            Console::SeriesS => "series-s",
            Console::SeriesX => "series-x",
        }
    }
}

/// How the player wants to play.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum InputKind {
    Controller,
    Keyboard,
    PlayStation,
}

impl InputKind {
    pub fn label(self) -> &'static str {
        match self {
            InputKind::Controller => "Controle Xbox",
            InputKind::Keyboard => "Teclado e mouse",
            InputKind::PlayStation => "DualSense / PS5",
        }
    }

    /// The `RAFX_CONTROLS` value this choice asks for.
    pub fn controls(self) -> &'static str {
        match self {
            InputKind::Keyboard => "mnk",
            _ => "pad",
        }
    }

    /// The `RAFX_PROMPTS` value this choice asks for.
    pub fn prompts(self) -> &'static str {
        match self {
            InputKind::Controller => "xbox",
            InputKind::Keyboard => "keys",
            InputKind::PlayStation => "playstation",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// The title executable last found or picked.
    pub game_exe: Option<PathBuf>,
    pub console: Console,
    pub input: InputKind,
    /// The NVIDIA shader heap last applied, in MiB.
    pub heap_mb: u32,
    /// The AMD-only options, passed to the title's run.
    pub amd_antilag: bool,
    pub amd_guard: bool,
    /// The larger view heap (`RAFX_VIEW_HEAP=uncapped`), for testing.
    pub view_heap_uncapped: bool,
    /// Discord Rich Presence: whether it shows.
    pub discord: bool,
    /// How the title is started (the same options the package's scripts read).
    pub start: StartOptions,
    /// The pipeline compiler's worker count: the runtime's own when unset.
    pub compile_threads: CompileThreads,
    /// The title's recording threads, when more than its five: the runtime's
    /// own (up to eight) when unset.
    pub record_threads: RecordThreads,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            game_exe: None,
            console: Console::SeriesX,
            input: InputKind::Controller,
            // 0: nothing applied yet. The real value is read from the driver.
            heap_mb: 0,
            amd_antilag: false,
            amd_guard: false,
            view_heap_uncapped: false,
            discord: true,
            start: StartOptions::default(),
            compile_threads: CompileThreads::Auto,
            record_threads: RecordThreads::Auto,
        }
    }
}

/// How the title is started: frame rate, output size, upscaler and stream
/// budget, as `series-x.cmd` reads them from `options.ini`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct StartOptions {
    pub fps: FpsCap,
    pub resolution: Resolution,
    pub upscaler: Upscaler,
    pub scale: UpscalerScale,
    /// The streamed-memory budget in MB: 0 keeps the title's own.
    pub stream_budget: u32,
}

impl Default for StartOptions {
    fn default() -> Self {
        StartOptions {
            fps: FpsCap::Fps30,
            resolution: Resolution::P1080,
            upscaler: Upscaler::Title,
            scale: UpscalerScale::Auto,
            stream_budget: 0,
        }
    }
}

impl StartOptions {
    /// The classic quick settings, as presets.
    pub fn series_s(&mut self) {
        self.stream_budget = 2500;
    }

    pub fn series_x(&mut self) {
        self.stream_budget = 0;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FpsCap {
    /// The title's own frame rate.
    Title,
    Fps30,
    Fps40,
    Fps60,
}

impl FpsCap {
    pub fn label(self) -> &'static str {
        match self {
            FpsCap::Title => "Padrão",
            FpsCap::Fps30 => "30",
            FpsCap::Fps40 => "40",
            FpsCap::Fps60 => "60",
        }
    }

    /// The `RAFX_FRAME_RATE` value, if any.
    pub fn value(self) -> Option<&'static str> {
        match self {
            FpsCap::Title => None,
            FpsCap::Fps30 => Some("30"),
            FpsCap::Fps40 => Some("40"),
            FpsCap::Fps60 => Some("60"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Resolution {
    Title,
    P720,
    P936,
    P1080,
    P1440,
    Uhd4k,
}

impl Resolution {
    pub fn label(self) -> &'static str {
        match self {
            Resolution::Title => "Padrão",
            Resolution::P720 => "720p",
            Resolution::P936 => "936p",
            Resolution::P1080 => "1080p",
            Resolution::P1440 => "1440p",
            Resolution::Uhd4k => "4K",
        }
    }

    /// The `RAFX_RESOLUTION` value, if any.
    pub fn value(self) -> Option<&'static str> {
        match self {
            Resolution::Title => None,
            Resolution::P720 => Some("720p"),
            Resolution::P936 => Some("936p"),
            Resolution::P1080 => Some("1080p"),
            Resolution::P1440 => Some("1440p"),
            Resolution::Uhd4k => Some("4k"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Upscaler {
    Title,
    Off,
    Dlss,
    Fsr,
    Ditto,
}

impl Upscaler {
    pub fn label(self) -> &'static str {
        match self {
            Upscaler::Title => "Padrão",
            Upscaler::Off => "Desligado",
            Upscaler::Dlss => "DLSS",
            Upscaler::Fsr => "FSR",
            Upscaler::Ditto => "DittoSR",
        }
    }

    /// The `RAFX_UPSCALER` value, if any.
    pub fn value(self) -> Option<&'static str> {
        match self {
            Upscaler::Title => None,
            Upscaler::Off => Some("off"),
            Upscaler::Dlss => Some("dlss"),
            Upscaler::Fsr => Some("fsr"),
            Upscaler::Ditto => Some("dittosr"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum UpscalerScale {
    Auto,
    Native,
    Quality,
    Balanced,
    Performance,
    Ultra,
}

impl UpscalerScale {
    pub fn label(self) -> &'static str {
        match self {
            UpscalerScale::Auto => "Auto",
            UpscalerScale::Native => "Nativo",
            UpscalerScale::Quality => "Qualidade",
            UpscalerScale::Balanced => "Equilibrado",
            UpscalerScale::Performance => "Desempenho",
            UpscalerScale::Ultra => "Ultra",
        }
    }

    /// The `RAFX_UPSCALER_SCALE` value, if any (Auto leaves it to the runtime).
    pub fn value(self) -> Option<&'static str> {
        match self {
            UpscalerScale::Auto => None,
            UpscalerScale::Native => Some("native"),
            UpscalerScale::Quality => Some("quality"),
            UpscalerScale::Balanced => Some("balanced"),
            UpscalerScale::Performance => Some("performance"),
            UpscalerScale::Ultra => Some("ultra performance"),
        }
    }
}

/// The pipeline compiler's worker count.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CompileThreads {
    Auto,
    Low,
    Medium,
    High,
    Max,
}

impl CompileThreads {
    pub fn label(self) -> &'static str {
        match self {
            CompileThreads::Auto => "Automático",
            CompileThreads::Low => "Econômico",
            CompileThreads::Medium => "Equilibrado",
            CompileThreads::High => "Alto",
            CompileThreads::Max => "Máximo",
        }
    }

    /// The `RAFX_PRELOAD_THREADS` value, if any.
    pub fn value(self) -> Option<&'static str> {
        match self {
            CompileThreads::Auto => None,
            CompileThreads::Low => Some("low"),
            CompileThreads::Medium => Some("medium"),
            CompileThreads::High => Some("high"),
            CompileThreads::Max => Some("max"),
        }
    }
}

/// The title's recording threads, when more than its five.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RecordThreads {
    Auto,
    Five,
    Six,
    Seven,
    Eight,
}

impl RecordThreads {
    pub fn label(self) -> &'static str {
        match self {
            RecordThreads::Auto => "Automático",
            RecordThreads::Five => "5",
            RecordThreads::Six => "6",
            RecordThreads::Seven => "7",
            RecordThreads::Eight => "8",
        }
    }

    /// The `RAFX_SUBRENDER_WORKERS` value, if any.
    pub fn value(self) -> Option<&'static str> {
        match self {
            RecordThreads::Auto => None,
            RecordThreads::Five => Some("5"),
            RecordThreads::Six => Some("6"),
            RecordThreads::Seven => Some("7"),
            RecordThreads::Eight => Some("8"),
        }
    }
}

/// The stream budget presets of the package's `options.ini`, in MB.
pub const STREAM_BUDGETS: [u32; 5] = [0, 1500, 2000, 2500, 3000];

/// The project's address, for the launcher's Discord presence and about card.
pub const REPO_URL: &str = "https://github.com/FaelSemW/Rafx-AMD";

/// The folder everything Rafx keeps for the user lives in.
pub fn base_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("RafxVictory")
}

impl Settings {
    fn file() -> PathBuf {
        base_dir().join("launcher-amd.json")
    }

    pub fn load() -> Settings {
        let read = |path| std::fs::read_to_string(path).ok().and_then(|text| serde_json::from_str::<Settings>(&text).ok());
        read(Self::file()).unwrap_or_else(|| {
            let mut settings = read(base_dir().join("launcher.json")).unwrap_or_default();
            settings.console = Console::SeriesS;
            settings.start = StartOptions {
                fps: FpsCap::Fps30,
                resolution: Resolution::P1080,
                upscaler: Upscaler::Fsr,
                scale: UpscalerScale::Performance,
                stream_budget: 2500,
            };
            settings
        })
    }

    pub fn save(&self) {
        let file = Self::file();
        let _ = std::fs::create_dir_all(base_dir());
        if let Ok(text) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(file, text);
        }
    }
}

/// The game folder: the exe's parent.
pub fn game_dir(exe: &Path) -> PathBuf {
    exe.parent().map(Path::to_path_buf).unwrap_or_default()
}
