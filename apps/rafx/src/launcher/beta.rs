//! Isolated configuration, runtime staging, SDK installation, and status helpers
//! for the Launcher's `Beta (Instável)` tab (`RafxBeta`, based on `v1.1.6`).
//!
//! Every download, synced runtime binary/shader folder, config file, cache, save,
//! and log for `RafxBeta` is strictly scoped inside `%LOCALAPPDATA%\RafxBeta`
//! (or `RAFXBETA_HOME`), never sharing files with `%LOCALAPPDATA%\Rafx`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use super::model::{dir_size_mb, parse_kv};

const EMBEDDED_BETA_BUNDLE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/rafxbeta-bundle.bin"));

const BETA_AGILITY_SCRIPT: &str = r#"
param(
    [string]$Version = '1.620.2',
    [string]$To = '',
    [string]$TempDir = ''
)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
[Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
if (-not $To) { throw 'missing -To destination folder' }
if (-not $TempDir) { $TempDir = Join-Path $env:LOCALAPPDATA 'RafxBeta\temp' }

$target = Join-Path $To 'D3D12Core.dll'
if (Test-Path $target) {
    $sig = Get-AuthenticodeSignature $target
    if ($sig.Status -eq 'Valid' -and $sig.SignerCertificate.Subject -like 'CN=Microsoft Corporation,*') {
        Write-Host "Microsoft Direct3D 12 Agility SDK $Version already installed in $To"
        exit 0
    }
}

Write-Host "Downloading Microsoft.Direct3D.D3D12 $Version from nuget.org (~22 MB) into $To..."
New-Item -ItemType Directory -Force $To | Out-Null
New-Item -ItemType Directory -Force $TempDir | Out-Null
$url = "https://api.nuget.org/v3-flatcontainer/microsoft.direct3d.d3d12/$Version/microsoft.direct3d.d3d12.$Version.nupkg"
$part = Join-Path $TempDir "microsoft.direct3d.d3d12.$Version.nupkg.part"
try {
    if (Get-Command curl.exe -ErrorAction SilentlyContinue) {
        & curl.exe --location --fail --silent --show-error --progress-bar --output $part $url
        if ($LASTEXITCODE -ne 0) { throw "could not download $url" }
    } else {
        Invoke-WebRequest -Uri $url -OutFile $part -UseBasicParsing
    }
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $zip = [IO.Compression.ZipFile]::OpenRead($part)
    try {
        $entry = $zip.Entries | Where-Object FullName -eq 'build/native/bin/x64/D3D12Core.dll'
        if (-not $entry) { throw 'package has no build/native/bin/x64/D3D12Core.dll' }
        $dll = "$target.part"
        [IO.Compression.ZipFileExtensions]::ExtractToFile($entry, $dll, $true)
        $layers = $zip.Entries | Where-Object FullName -eq 'build/native/bin/x64/d3d12SDKLayers.dll'
        if ($layers) {
            [IO.Compression.ZipFileExtensions]::ExtractToFile($layers, (Join-Path $To 'd3d12SDKLayers.dll'), $true)
        }
        $lic = $zip.Entries | Where-Object FullName -eq 'LICENSE.txt'
        if ($lic) {
            [IO.Compression.ZipFileExtensions]::ExtractToFile($lic, (Join-Path $To 'microsoft-d3d12-license.txt'), $true)
        }
    } finally {
        $zip.Dispose()
    }
    $sig = Get-AuthenticodeSignature $dll
    if ($sig.Status -ne 'Valid' -or $sig.SignerCertificate.Subject -notlike 'CN=Microsoft Corporation,*') {
        Remove-Item $dll -Force -ErrorAction SilentlyContinue
        throw "D3D12Core.dll signature check failed ($($sig.Status))"
    }
    Move-Item $dll $target -Force
} finally {
    Remove-Item $part -Force -ErrorAction SilentlyContinue
}
Write-Host ('  D3D12Core.dll {0:N1} MB ({1}), signed by Microsoft, installed in {2}' -f ((Get-Item $target).Length / 1MB), $Version, $To)
"#;

/// Root directory for all `RafxBeta` downloads, caches, saves, settings, and logs.
pub fn beta_home_dir() -> PathBuf {
    if let Some(explicit) = std::env::var_os("RAFXBETA_HOME").filter(|v| !v.is_empty()) {
        return PathBuf::from(explicit);
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty()) {
        return PathBuf::from(local).join("RafxBeta");
    }
    PathBuf::from("RafxBeta")
}

pub fn beta_bin_dir() -> PathBuf {
    beta_home_dir().join("bin")
}

pub fn beta_cache_dir() -> PathBuf {
    std::env::var_os("RAFXBETA_CACHE_DIR")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| beta_home_dir().join("cache"))
}

pub fn beta_data_dir() -> PathBuf {
    std::env::var_os("RAFXBETA_DATA_DIR")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| beta_home_dir().join("data"))
}

pub fn beta_logs_dir() -> PathBuf {
    beta_home_dir().join("logs")
}

pub fn beta_temp_dir() -> PathBuf {
    beta_home_dir().join("temp")
}

pub fn launcher_file() -> PathBuf {
    beta_home_dir().join("rafxbeta-launcher.txt")
}

/// Counts files inside `%LOCALAPPDATA%\RafxBeta\cache` so play logs show whether startup was cold (`0`) or warm.
pub fn beta_cache_file_count() -> usize {
    fn walk(dir: &Path, count: &mut usize) {
        if let Ok(rd) = std::fs::read_dir(dir) {
            for ent in rd.flatten() {
                let p = ent.path();
                if ent.file_type().is_ok_and(|t| t.is_dir()) {
                    walk(&p, count);
                } else {
                    *count += 1;
                }
            }
        }
    }
    let dir = beta_cache_dir();
    if !dir.is_dir() {
        return 0;
    }
    let mut n = 0;
    walk(&dir, &mut n);
    n
}

fn unix_secs_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Returns a unique session `.log` path inside `%LOCALAPPDATA%\RafxBeta\logs`.
pub fn create_beta_session_log_path(prefix: &str) -> PathBuf {
    let dir = beta_logs_dir();
    let _ = std::fs::create_dir_all(&dir);
    dir.join(format!("rafxbeta-{prefix}-{}-{}.log", unix_secs_now(), std::process::id()))
}

/// Appends diagnostic lines immediately to `%LOCALAPPDATA%\RafxBeta\logs\rafxbeta-launcher.log`.
pub fn append_beta_launcher_log(lines: &[String]) {
    use std::io::Write;
    let dir = beta_logs_dir();
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("rafxbeta-launcher.log"))
    {
        let ts = unix_secs_now();
        for line in lines {
            let _ = writeln!(f, "[{ts}] {line}");
        }
        let _ = f.flush();
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BetaConfig {
    pub game_exe: Option<PathBuf>,
    pub console: String,
    pub stream_budget: String,
    pub pipeline_wait_ms: String,
    pub texture_detail: String,
    pub preload_threads: String,
    pub resolution: String,
    pub fps: String,
    pub upscaler: String,
    pub upscaler_scale: String,
    pub framegen: String,
    pub frame_generator: String,
    pub display_mode: String,
    pub controls: String,
    pub prompts: String,
    pub mfg_unlocker: bool,
    pub skip_intro: bool,
    pub perf_overlay: bool,
    pub extra: BTreeMap<String, String>,
}

impl Default for BetaConfig {
    fn default() -> Self {
        Self {
            game_exe: None,
            console: "".to_owned(),
            stream_budget: "".to_owned(),
            pipeline_wait_ms: "".to_owned(),
            texture_detail: "".to_owned(),
            preload_threads: "".to_owned(),
            resolution: "".to_owned(),
            fps: "60".to_owned(),
            upscaler: "".to_owned(),
            upscaler_scale: "".to_owned(),
            framegen: "".to_owned(),
            frame_generator: "".to_owned(),
            display_mode: "".to_owned(),
            controls: "".to_owned(),
            prompts: "auto".to_owned(),
            mfg_unlocker: false,
            skip_intro: true,
            perf_overlay: false,
            extra: BTreeMap::new(),
        }
    }
}

impl BetaConfig {
    pub fn from_text(text: &str) -> Self {
        let mut cfg = Self::default();
        let mut extra = BTreeMap::new();
        let pairs = parse_kv(text);
        let is_v2 = pairs.iter().any(|(k, v)| k == "BETA_PROFILE_V2" && v == "1");
        if !is_v2 {
            // Migrate legacy pre-Projeto-Burro configs cleanly while keeping GAME_EXE.
            for (k, v) in pairs {
                if k == "GAME_EXE" && !v.is_empty() {
                    cfg.game_exe = Some(PathBuf::from(v));
                }
            }
            return cfg;
        }
        for (k, v) in pairs {
            match k.as_str() {
                "BETA_PROFILE_V2" => {}
                "GAME_EXE" if !v.is_empty() => cfg.game_exe = Some(PathBuf::from(v)),
                "BETA_CONSOLE" if matches!(v.as_str(), "" | "series-s" | "series-x") => cfg.console = v,
                "BETA_STREAM_BUDGET" if v.is_empty() || v.parse::<u64>().is_ok() => {
                    cfg.stream_budget = v
                }
                "BETA_PIPELINE_WAIT_MS" if v.is_empty() || v.parse::<u32>().is_ok() => {
                    cfg.pipeline_wait_ms = v
                }
                "BETA_TEXTURE_DETAIL"
                    if matches!(v.as_str(), "" | "full" | "1 level down" | "2 levels down") =>
                {
                    cfg.texture_detail = v
                }
                "BETA_PRELOAD_THREADS"
                    if matches!(v.as_str(), "" | "low" | "medium" | "high" | "max") =>
                {
                    cfg.preload_threads = v
                }
                "BETA_RESOLUTION" => cfg.resolution = v,
                "BETA_FPS" if matches!(v.as_str(), "" | "30" | "40" | "60") => cfg.fps = v,
                "BETA_UPSCALER" => cfg.upscaler = v,
                "BETA_UPSCALER_SCALE" => cfg.upscaler_scale = v,
                "BETA_FRAMEGEN" if matches!(v.as_str(), "" | "off" | "2x" | "3x" | "4x") => {
                    cfg.framegen = v
                }
                "BETA_FRAME_GENERATOR" => cfg.frame_generator = v,
                "BETA_DISPLAY_MODE"
                    if matches!(v.as_str(), "" | "windowed" | "borderless" | "fullscreen") =>
                {
                    cfg.display_mode = v
                }
                "BETA_CONTROLS" if matches!(v.as_str(), "" | "auto" | "mnk" | "pad") => {
                    cfg.controls = v
                }
                "BETA_PROMPTS"
                    if matches!(v.as_str(), "" | "auto" | "playstation" | "keys" | "xbox") =>
                {
                    cfg.prompts = v
                }
                "BETA_MFG_UNLOCKER" => cfg.mfg_unlocker = v == "1",
                "BETA_SKIP_INTRO" => cfg.skip_intro = v != "0",
                "BETA_PERF_OVERLAY" => cfg.perf_overlay = v == "1",
                _ if !v.is_empty() => {
                    extra.insert(k, v);
                }
                _ => {}
            }
        }
        cfg.extra = extra;
        cfg
    }

    pub fn to_text(&self) -> String {
        let mut out = String::from("# Saved by Rafx Launcher — Beta (Instavel) isolated config\r\n");
        out.push_str("BETA_PROFILE_V2=1\r\n");
        if let Some(p) = &self.game_exe {
            out.push_str(&format!("GAME_EXE={}\r\n", p.display()));
        }
        let pairs: [(&str, &str); 17] = [
            ("BETA_CONSOLE", &self.console),
            ("BETA_STREAM_BUDGET", &self.stream_budget),
            ("BETA_PIPELINE_WAIT_MS", &self.pipeline_wait_ms),
            ("BETA_TEXTURE_DETAIL", &self.texture_detail),
            ("BETA_PRELOAD_THREADS", &self.preload_threads),
            ("BETA_RESOLUTION", &self.resolution),
            ("BETA_FPS", &self.fps),
            ("BETA_UPSCALER", &self.upscaler),
            ("BETA_UPSCALER_SCALE", &self.upscaler_scale),
            ("BETA_FRAMEGEN", &self.framegen),
            ("BETA_FRAME_GENERATOR", &self.frame_generator),
            ("BETA_DISPLAY_MODE", &self.display_mode),
            ("BETA_CONTROLS", &self.controls),
            ("BETA_PROMPTS", &self.prompts),
            ("BETA_MFG_UNLOCKER", if self.mfg_unlocker { "1" } else { "0" }),
            ("BETA_SKIP_INTRO", if self.skip_intro { "1" } else { "0" }),
            ("BETA_PERF_OVERLAY", if self.perf_overlay { "1" } else { "0" }),
        ];
        for (k, v) in pairs {
            if !v.is_empty() {
                out.push_str(&format!("{k}={v}\r\n"));
            }
        }
        for (k, v) in &self.extra {
            if !v.is_empty() {
                out.push_str(&format!("{k}={v}\r\n"));
            }
        }
        out
    }

    pub fn build_run_args(&self) -> Vec<String> {
        let mut args = vec!["run".to_owned()];
        if let Some(exe) = &self.game_exe {
            args.push(exe.to_string_lossy().into_owned());
        }
        args.push("--execute".to_owned());
        if !self.console.is_empty() {
            args.push("--console".to_owned());
            args.push(self.console.clone());
        }
        if let Ok(mb) = self.stream_budget.trim().parse::<u64>()
            && mb > 0
        {
            args.push("--stream-budget".to_owned());
            args.push(mb.to_string());
        }
        if self.skip_intro {
            args.push("--".to_owned());
            args.push("-skipToIIS".to_owned());
        }
        args
    }

    /// Environment variables strictly isolating `rafxbeta.exe` to `%LOCALAPPDATA%\RafxBeta`
    /// and mirroring `launch.ps1`'s clean defaults without forced overrides.
    pub fn build_env(&self) -> Vec<(String, String)> {
        let home = beta_home_dir();
        let bin = beta_bin_dir();
        let mut env = vec![
            ("RAFXBETA_HOME".to_owned(), home.to_string_lossy().into_owned()),
            ("RAFXBETA_CACHE_DIR".to_owned(), beta_cache_dir().to_string_lossy().into_owned()),
            ("RAFXBETA_DATA_DIR".to_owned(), beta_data_dir().to_string_lossy().into_owned()),
            ("RAFXBETA_SHADER_REPLACE".to_owned(), bin.join("shader-replace").to_string_lossy().into_owned()),
            ("RAFXBETA_DS_TRIGGERS".to_owned(), "1".to_owned()),
            ("RAFXBETA_PROMPTS".to_owned(), if self.prompts.is_empty() { "auto" } else { &self.prompts }.to_owned()),
            ("RAFXBETA_TRAINER".to_owned(), "1".to_owned()),
        ];
        if home.join("controls.ini").is_file() {
            env.push(("RAFXBETA_CONTROLS_INI".to_owned(), home.join("controls.ini").to_string_lossy().into_owned()));
        }
        if self.mfg_unlocker {
            env.push(("RAFXBETA_MFG_UNLOCKER".to_owned(), "1".to_owned()));
        }
        if self.perf_overlay {
            env.push(("RAFXBETA_PERF_OVERLAY".to_owned(), "1".to_owned()));
        }
        if let Ok(ms) = self.pipeline_wait_ms.trim().parse::<u32>()
            && ms > 0
        {
            env.push(("RAFXBETA_PIPELINE_WAIT_MS".to_owned(), ms.to_string()));
        }
        for (var, val) in [
            ("RAFXBETA_FRAME_RATE", self.fps.as_str()),
            ("RAFXBETA_DISPLAY_MODE", self.display_mode.as_str()),
            ("RAFXBETA_CONTROLS", self.controls.as_str()),
            ("RAFXBETA_FRAME_GENERATION", self.framegen.as_str()),
            ("RAFXBETA_TEXTURE_DETAIL", self.texture_detail.as_str()),
            ("RAFXBETA_PRELOAD_THREADS", self.preload_threads.as_str()),
            ("RAFXBETA_RESOLUTION", self.resolution.as_str()),
            ("RAFXBETA_UPSCALER", self.upscaler.as_str()),
            ("RAFXBETA_UPSCALER_SCALE", self.upscaler_scale.as_str()),
            ("RAFXBETA_FRAME_GENERATOR", self.frame_generator.as_str()),
        ] {
            if !val.is_empty() {
                env.push((var.to_owned(), val.to_owned()));
            }
        }
        if let Some(dlss) = find_beta_dlss_dir(&home) {
            env.push(("RAFXBETA_DLSS_PATH".to_owned(), dlss.to_string_lossy().into_owned()));
        }
        if let Some(fsr) = find_beta_fsr_dir(&home) {
            env.push(("RAFXBETA_FSR_PATH".to_owned(), fsr.to_string_lossy().into_owned()));
        }
        let dittosr = home.join("dittosr");
        if dittosr.join("amd_fidelityfx_dx12.dll").is_file() {
            env.push(("RAFXBETA_DITTOSR_PATH".to_owned(), dittosr.to_string_lossy().into_owned()));
        }
        for (k, v) in &self.extra {
            env.push((k.clone(), v.clone()));
        }
        env
    }

    /// Environment for offline pipeline precompilation (`RAFXBETA_PRELOAD=1`) into `%LOCALAPPDATA%\RafxBeta\cache`.
    pub fn build_preload_env(&self) -> Vec<(String, String)> {
        let mut env = self.build_env();
        env.retain(|(k, _)| k != "RAFXBETA_PRELOAD");
        env.push(("RAFXBETA_PRELOAD".to_owned(), "1".to_owned()));
        env
    }
}

pub fn load_beta_config(fallback_game: Option<&Path>) -> BetaConfig {
    let text = std::fs::read_to_string(launcher_file()).unwrap_or_default();
    let mut cfg = BetaConfig::from_text(&text);
    if cfg.game_exe.is_none() {
        cfg.game_exe = fallback_game.map(Path::to_path_buf);
    }
    cfg
}

pub fn save_beta_config(cfg: &BetaConfig) -> std::io::Result<()> {
    let home = beta_home_dir();
    std::fs::create_dir_all(&home)?;
    std::fs::write(launcher_file(), cfg.to_text())
}

#[derive(Clone, Debug, Default)]
pub struct BetaStatus {
    pub embedded_ready: bool,
    pub source_exe: Option<PathBuf>,
    pub source_shaders: Option<PathBuf>,
    pub bin_ready: bool,
    pub d3d12_installed: bool,
    pub dlss_installed: bool,
    pub fsr_installed: bool,
    pub mfg_installed: bool,
    pub nv_heap_mb: Option<Option<u32>>,
    pub cache_mb: u64,
    pub saves_mb: u64,
    pub logs_mb: u64,
}

pub fn find_beta_dlss_dir(home: &Path) -> Option<PathBuf> {
    [
        home.join("bin").join("dlss"),
        home.join("dlss"),
        home.join("nvidia-sdk").join("Streamline").join("bin").join("x64"),
    ]
    .into_iter()
    .find(|d| d.join("nvngx_dlss.dll").is_file())
}

/// Returns whether `dir` contains the complete FidelityFX SDK trio (loader, upscaler, and framegen).
pub fn has_all_fsr_dlls(dir: &Path) -> bool {
    dir.join("amd_fidelityfx_loader_dx12.dll").is_file()
        && dir.join("amd_fidelityfx_upscaler_dx12.dll").is_file()
        && dir.join("amd_fidelityfx_framegeneration_dx12.dll").is_file()
}

pub fn find_beta_fsr_dir(home: &Path) -> Option<PathBuf> {
    [home.join("bin").join("fsr"), home.join("fsr"), home.join("amd-fidelityfx")]
        .into_iter()
        .find(|d| has_all_fsr_dlls(d))
}

pub fn has_embedded_beta() -> bool {
    EMBEDDED_BETA_BUNDLE.len() > 12 && EMBEDDED_BETA_BUNDLE.starts_with(b"RFXB")
}

fn sanitize_bundle_rel(rel: &str) -> Result<PathBuf, String> {
    let mut clean = PathBuf::new();
    for comp in Path::new(rel).components() {
        match comp {
            std::path::Component::Normal(part) => clean.push(part),
            _ => return Err(format!("Caminho inválido no bundle RafxBeta: {rel}")),
        }
    }
    if clean.as_os_str().is_empty() {
        return Err("Entrada vazia no bundle RafxBeta".to_owned());
    }
    Ok(clean)
}

fn unpack_bundle_into(bundle: &[u8], dst_dir: &Path) -> Result<(), String> {
    if bundle.len() <= 12 || !bundle.starts_with(b"RFXB") {
        return Err("Bundle embutido do RafxBeta inválido ou vazio.".to_owned());
    }
    let raw_len = u64::from_le_bytes(bundle[4..12].try_into().map_err(|_| "Cabeçalho RFXB inválido")?) as usize;
    let mut raw = vec![0u8; raw_len];
    let (got, rc) = zlib_rs::decompress_slice(&mut raw, &bundle[12..], zlib_rs::InflateConfig::default());
    if rc != zlib_rs::ReturnCode::Ok || got.len() != raw_len {
        return Err(format!("Falha ao descomprimir bundle RafxBeta ({rc:?})"));
    }

    let mut cur = &raw[..];
    let read_u16 = |b: &mut &[u8]| -> Result<u16, String> {
        if b.len() < 2 {
            return Err("Bundle RafxBeta truncado (u16)".to_owned());
        }
        let v = u16::from_le_bytes([b[0], b[1]]);
        *b = &b[2..];
        Ok(v)
    };
    let read_u32 = |b: &mut &[u8]| -> Result<u32, String> {
        if b.len() < 4 {
            return Err("Bundle RafxBeta truncado (u32)".to_owned());
        }
        let v = u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
        *b = &b[4..];
        Ok(v)
    };
    let read_u64 = |b: &mut &[u8]| -> Result<u64, String> {
        if b.len() < 8 {
            return Err("Bundle RafxBeta truncado (u64)".to_owned());
        }
        let v = u64::from_le_bytes(b[..8].try_into().expect("8 bytes"));
        *b = &b[8..];
        Ok(v)
    };

    let count = read_u32(&mut cur)?;
    for _ in 0..count {
        let path_len = read_u16(&mut cur)? as usize;
        if cur.len() < path_len {
            return Err("Bundle RafxBeta truncado (caminho)".to_owned());
        }
        let rel_str = std::str::from_utf8(&cur[..path_len]).map_err(|e| e.to_string())?;
        cur = &cur[path_len..];
        let rel = sanitize_bundle_rel(rel_str)?;
        let data_len = read_u64(&mut cur)? as usize;
        if cur.len() < data_len {
            return Err("Bundle RafxBeta truncado (dados)".to_owned());
        }
        let data = &cur[..data_len];
        cur = &cur[data_len..];

        let out = dst_dir.join(rel);
        if let Some(parent) = out.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("Falha ao criar {}: {e}", parent.display()))?;
        }
        std::fs::write(&out, data).map_err(|e| format!("Falha ao extrair {}: {e}", out.display()))?;
    }
    Ok(())
}

pub fn find_beta_source_exe(exe_dir: &Path) -> Option<PathBuf> {
    let mut candidates = vec![
        beta_bin_dir().join("rafxbeta.exe"),
        exe_dir.join("beta").join("rafxbeta.exe"),
        exe_dir.join("rafxbeta.exe"),
    ];
    for anc in exe_dir.ancestors() {
        candidates.push(anc.join("beta").join("target").join("release").join("rafxbeta.exe"));
        candidates.push(anc.join("beta").join("target").join("debug").join("rafxbeta.exe"));
    }
    candidates.into_iter().find(|p| p.is_file())
}

pub fn find_beta_source_shaders(exe_dir: &Path, source_exe: Option<&Path>) -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(exe) = source_exe
        && let Some(dir) = exe.parent()
    {
        candidates.push(dir.join("shader-replace"));
        if let Some(target_dir) = dir.parent() {
            candidates.push(target_dir.join("shader-replace"));
        }
    }
    candidates.push(exe_dir.join("beta").join("shader-replace"));
    for anc in exe_dir.ancestors() {
        candidates.push(anc.join("beta").join("target").join("shader-replace"));
    }
    candidates.push(beta_bin_dir().join("shader-replace"));
    candidates.into_iter().find(|d| d.is_dir())
}

pub fn inspect_beta_status(exe_dir: &Path) -> BetaStatus {
    let home = beta_home_dir();
    let bin = beta_bin_dir();
    let cache = beta_cache_dir();
    let data = beta_data_dir();
    let source_exe = find_beta_source_exe(exe_dir);
    let source_shaders = find_beta_source_shaders(exe_dir, source_exe.as_deref());
    let bin_ready = bin.join("rafxbeta.exe").is_file() && bin.join("shader-replace").is_dir();

    BetaStatus {
        embedded_ready: has_embedded_beta(),
        source_exe,
        source_shaders,
        bin_ready,
        d3d12_installed: bin.join("D3D12").join("D3D12Core.dll").is_file(),
        dlss_installed: find_beta_dlss_dir(&home).is_some(),
        fsr_installed: find_beta_fsr_dir(&home).is_some(),
        mfg_installed: home.join("mfg").join("MFGUnlocker.dll").is_file()
            || home.join("mfg").join("winmm.dll").is_file(),
        nv_heap_mb: query_beta_nv_heap(exe_dir),
        cache_mb: dir_size_mb(&cache),
        saves_mb: dir_size_mb(&data.join("7952987A").join("saves")) + dir_size_mb(&data.join("saves")),
        logs_mb: dir_size_mb(&beta_logs_dir()),
    }
}

/// Parses the output of `rafxbeta.exe nv-profile`:
/// `Some(Some(mb))` when set (`1024 MiB` / `2048 MiB`), `Some(None)` at driver default 512 MiB,
/// or `None` when NVIDIA driver/binary is unavailable.
pub fn parse_nv_profile_output(text: &str) -> Option<Option<u32>> {
    for line in text.lines() {
        let lower = line.to_ascii_lowercase();
        if let Some(at) = lower.find("shader heap ") {
            let rest = &lower[at + "shader heap ".len()..];
            if rest.starts_with("not set") {
                return Some(None);
            }
            if let Some(num) = rest.split_whitespace().next().and_then(|w| w.parse::<u32>().ok()) {
                return Some(Some(num));
            }
        }
    }
    None
}

pub fn query_beta_nv_heap(exe_dir: &Path) -> Option<Option<u32>> {
    let exe = find_beta_source_exe(exe_dir)?;
    let mut cmd = std::process::Command::new(exe);
    cmd.arg("nv-profile")
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    parse_nv_profile_output(&String::from_utf8_lossy(&out.stdout))
}

/// Queries `rafxbeta.exe nv-profile` and returns the combined stdout/stderr report for diagnostics.
pub fn query_beta_nv_profile_report(beta_exe: &Path) -> String {
    let mut cmd = std::process::Command::new(beta_exe);
    cmd.arg("nv-profile").stdin(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    match cmd.output() {
        Ok(out) => {
            let stdout = String::from_utf8_lossy(&out.stdout).trim().to_owned();
            let stderr = String::from_utf8_lossy(&out.stderr).trim().to_owned();
            format!("exit={} stdout=[{}] stderr=[{}]", out.status, stdout, stderr)
        }
        Err(e) => format!("failed to run nv-profile: {e}"),
    }
}

/// Runs `rafxbeta.exe nv-profile --mb <mb>` with UAC Administrator elevation so NVIDIA driver
/// setting `0x001ABC0F` (`RafxBeta (shader heap)`) is saved cleanly, returning `(applied_mb, diagnostic_report)`.
#[cfg(windows)]
pub fn run_elevated_nv_profile(beta_exe: &Path, mb: u32) -> Result<(Option<u32>, String), String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let temp = beta_temp_dir();
    let _ = std::fs::create_dir_all(&temp);
    let stamp = unix_secs_now();
    let pid = std::process::id();
    let script_path = temp.join(format!("nv-profile-{stamp}-{pid}.ps1"));
    let out_path = temp.join(format!("nv-profile-{stamp}-{pid}.log"));
    let exe_escaped = beta_exe.to_string_lossy().replace('\'', "''");
    let out_escaped = out_path.to_string_lossy().replace('\'', "''");
    let script = format!(
        "$out = & '{exe_escaped}' nv-profile --mb {mb} 2>&1\r\n\
         $rc = $LASTEXITCODE\r\n\
         $out | Out-File -FilePath '{out_escaped}' -Encoding utf8\r\n\
         exit $rc\r\n"
    );
    std::fs::write(&script_path, script)
        .map_err(|e| format!("Falha ao preparar script UAC: {e}"))?;
    let script_escaped = script_path.to_string_lossy().replace('\'', "''");
    let ps = format!(
        "$p = Start-Process -FilePath 'powershell.exe' -ArgumentList '-NoProfile','-ExecutionPolicy','Bypass','-File','{script_escaped}' -Verb RunAs -Wait -PassThru -WindowStyle Hidden; exit $p.ExitCode"
    );
    let status = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &ps])
        .stdin(std::process::Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .status();
    let elevated_out = std::fs::read_to_string(&out_path).unwrap_or_default().trim().to_owned();
    let _ = std::fs::remove_file(&script_path);
    let _ = std::fs::remove_file(&out_path);

    let report_after = query_beta_nv_profile_report(beta_exe);
    let full_report = format!("elevated_out=[{elevated_out}] | post_check=[{report_after}]");

    let status = status.map_err(|e| format!("Falha ao solicitar elevação UAC: {e} | {full_report}"))?;
    if !status.success() {
        return Err(format!(
            "Elevação UAC cancelada ou nv-profile retornou erro ({status}). {full_report}"
        ));
    }
    let out = std::process::Command::new(beta_exe)
        .arg("nv-profile")
        .stdin(std::process::Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("Erro ao verificar perfil NVIDIA: {e} | {full_report}"))?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    match parse_nv_profile_output(&stdout) {
        Some(Some(applied)) => Ok((Some(applied), full_report)),
        _ => Err(format!("Perfil NVIDIA não pôde ser confirmado. {full_report}")),
    }
}

fn copy_file_if_changed(src: &Path, dst: &Path) -> std::io::Result<()> {
    if let (Ok(sm), Ok(dm)) = (std::fs::metadata(src), std::fs::metadata(dst)) {
        if sm.len() == dm.len() && sm.modified().ok() == dm.modified().ok() {
            return Ok(());
        }
    }
    if let Some(parent) = dst.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::copy(src, dst)?;
    Ok(())
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)?.flatten() {
        let s = entry.path();
        let d = dst.join(entry.file_name());
        if entry.file_type().is_ok_and(|t| t.is_dir()) {
            copy_dir_recursive(&s, &d)?;
        } else {
            copy_file_if_changed(&s, &d)?;
        }
    }
    Ok(())
}

fn sync_optional_sibling_sdks(exe_dir: &Path, bin: &Path) {
    let mut roots = vec![exe_dir.join("beta"), exe_dir.join("Projeto Burro").join("bin")];
    for anc in exe_dir.ancestors() {
        roots.push(anc.join("Projeto Burro").join("bin"));
        roots.push(anc.join("beta").join("target").join("release"));
    }
    for src_root in roots {
        if !src_root.is_dir() {
            continue;
        }
        for sub in ["dlss", "fsr", "D3D12"] {
            let src = src_root.join(sub);
            let dst = bin.join(sub);
            let needs_copy = !dst.is_dir()
                || (sub == "D3D12" && !dst.join("D3D12Core.dll").is_file())
                || (sub == "fsr" && !has_all_fsr_dlls(&dst) && has_all_fsr_dlls(&src));
            if src.is_dir() && needs_copy {
                let _ = copy_dir_recursive(&src, &dst);
            }
        }
        for dll in ["msvcp140.dll", "vcruntime140.dll", "vcruntime140_1.dll"] {
            let src = src_root.join(dll);
            let dst = bin.join(dll);
            if src.is_file() && !dst.is_file() {
                let _ = copy_file_if_changed(&src, &dst);
            }
        }
    }
}

/// Ensures `%LOCALAPPDATA%\RafxBeta` and `bin\{rafxbeta.exe, shader-replace}` exist and match
/// the embedded bundle inside `rafx.exe` (or the latest local compiled binary in dev builds).
pub fn sync_beta_runtime(exe_dir: &Path) -> Result<PathBuf, String> {
    let home = beta_home_dir();
    let bin = beta_bin_dir();
    for sub in ["bin", "cache", "data", "logs", "temp", "mods", "mfg"] {
        std::fs::create_dir_all(home.join(sub))
            .map_err(|e| format!("Falha ao criar pasta %LOCALAPPDATA%\\RafxBeta\\{sub}: {e}"))?;
    }
    let dst_exe = bin.join("rafxbeta.exe");
    let dst_shaders = bin.join("shader-replace");

    if has_embedded_beta() {
        let want_hash = blake3::hash(EMBEDDED_BETA_BUNDLE).to_hex().to_string();
        let stamp_file = bin.join(".bundle-blake3");
        let already = dst_exe.is_file()
            && dst_shaders.is_dir()
            && std::fs::read_to_string(&stamp_file).ok().as_deref() == Some(want_hash.as_str());
        if !already {
            unpack_bundle_into(EMBEDDED_BETA_BUNDLE, &bin)?;
            let _ = std::fs::write(&stamp_file, want_hash);
        }
        sync_optional_sibling_sdks(exe_dir, &bin);
        return Ok(dst_exe);
    }

    let mut local_candidates = vec![
        exe_dir.join("beta").join("rafxbeta.exe"),
        exe_dir.join("rafxbeta.exe"),
    ];
    for anc in exe_dir.ancestors() {
        local_candidates.push(anc.join("beta").join("target").join("release").join("rafxbeta.exe"));
        local_candidates.push(anc.join("beta").join("target").join("debug").join("rafxbeta.exe"));
    }
    let src_exe = local_candidates
        .into_iter()
        .find(|p| p.is_file())
        .or_else(|| dst_exe.is_file().then(|| dst_exe.clone()))
        .ok_or_else(|| {
            "Binário `rafxbeta.exe` não encontrado embutido nem ao lado do executável.".to_owned()
        })?;
    if src_exe != dst_exe {
        copy_file_if_changed(&src_exe, &dst_exe)
            .map_err(|e| format!("Falha ao copiar {}: {e}", dst_exe.display()))?;
    }
    let src_shaders = find_beta_source_shaders(exe_dir, Some(&src_exe)).ok_or_else(|| {
        "Pasta `shader-replace` do RafxBeta não encontrada.".to_owned()
    })?;
    if src_shaders != dst_shaders {
        copy_dir_recursive(&src_shaders, &dst_shaders)
            .map_err(|e| format!("Falha ao sincronizar {}: {e}", dst_shaders.display()))?;
    }
    sync_optional_sibling_sdks(exe_dir, &bin);
    Ok(dst_exe)
}

#[cfg(windows)]
pub fn fetch_beta_agility_1620(to: &Path) -> anyhow::Result<()> {
    use anyhow::Context;
    std::fs::create_dir_all(to).with_context(|| format!("creating {}", to.display()))?;
    let temp = beta_temp_dir();
    std::fs::create_dir_all(&temp).with_context(|| format!("creating {}", temp.display()))?;
    let script = temp.join(format!("rafxbeta-get-d3d12-{}.ps1", std::process::id()));
    std::fs::write(&script, BETA_AGILITY_SCRIPT)
        .with_context(|| format!("writing {}", script.display()))?;
    let status = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
        .arg(&script)
        .arg("-Version")
        .arg("1.620.2")
        .arg("-To")
        .arg(to)
        .arg("-TempDir")
        .arg(&temp)
        .status()
        .context("starting Windows PowerShell")?;
    let _ = std::fs::remove_file(&script);
    anyhow::ensure!(
        status.success() && to.join("D3D12Core.dll").is_file(),
        "Agility SDK 1.620.2 para RafxBeta não foi instalado (ver log)"
    );
    Ok(())
}

#[cfg(windows)]
pub fn install_beta_sdk(kind: &str, exe_dir: &Path) -> anyhow::Result<()> {
    let home = beta_home_dir();
    std::fs::create_dir_all(&home)?;
    match kind {
        "sync" => {
            sync_beta_runtime(exe_dir).map_err(anyhow::Error::msg)?;
            println!("Binários RafxBeta sincronizados em {}", beta_bin_dir().display());
            Ok(())
        }
        "d3d12" => {
            let _ = sync_beta_runtime(exe_dir);
            fetch_beta_agility_1620(&beta_bin_dir().join("D3D12"))
        }
        "dlss" => crate::play::fetch_dlss_to(&home.join("nvidia-sdk")),
        "fsr" => crate::play::fetch_fsr_to(&home.join("fsr")),
        "mfg" => crate::play::fetch_mfg_to(&home.join("mfg")),
        other => anyhow::bail!("SDK Beta desconhecido: {other}"),
    }
}

pub fn clear_beta_cache() -> std::io::Result<()> {
    for dir in [beta_cache_dir(), beta_temp_dir()] {
        if dir.is_dir() {
            std::fs::remove_dir_all(&dir)?;
        }
        std::fs::create_dir_all(&dir)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn beta_config_roundtrips_and_scopes_env_to_rafxbeta_home() {
        let def = BetaConfig::default();
        assert_eq!(def.fps, "60");
        assert_eq!(def.console, "");
        assert_eq!(def.display_mode, "");
        assert_eq!(def.pipeline_wait_ms, "");
        assert!(def.skip_intro);

        // Old v1 config resets stale forced overrides cleanly while keeping GAME_EXE.
        let legacy = "GAME_EXE=D:\\Games\\game_scarlett_master.exe\r\nBETA_CONSOLE=series-x\r\nBETA_FPS=30\r\nBETA_DISPLAY_MODE=fullscreen\r\n";
        let migrated = BetaConfig::from_text(legacy);
        assert_eq!(migrated.game_exe, Some(PathBuf::from(r"D:\Games\game_scarlett_master.exe")));
        assert_eq!(migrated.fps, "60");
        assert_eq!(migrated.console, "");
        assert_eq!(migrated.display_mode, "");

        let cfg = BetaConfig {
            game_exe: Some(PathBuf::from(r"D:\Games\game_scarlett_master.exe")),
            console: "series-s".to_owned(),
            stream_budget: "2500".to_owned(),
            pipeline_wait_ms: "8".to_owned(),
            texture_detail: "1 level down".to_owned(),
            preload_threads: "medium".to_owned(),
            resolution: "1920x1080".to_owned(),
            fps: "60".to_owned(),
            upscaler: "dlss".to_owned(),
            upscaler_scale: "quality".to_owned(),
            framegen: "2x".to_owned(),
            frame_generator: "mvfg".to_owned(),
            mfg_unlocker: true,
            ..Default::default()
        };
        let encoded = cfg.to_text();
        assert!(encoded.contains("BETA_PROFILE_V2=1"));
        let decoded = BetaConfig::from_text(&encoded);
        assert_eq!(decoded, cfg);

        let args = cfg.build_run_args();
        assert_eq!(args[0], "run");
        assert!(args.contains(&"--execute".to_owned()));
        assert!(args.contains(&"series-s".to_owned()));
        assert!(args.windows(2).any(|w| w == ["--stream-budget", "2500"]));
        assert!(args.windows(2).any(|w| w == ["--", "-skipToIIS"]));

        let bare_dlss = tempfile::tempdir().unwrap();
        let bin_dlss = bare_dlss.path().join("bin").join("dlss");
        std::fs::create_dir_all(&bin_dlss).unwrap();
        std::fs::write(bin_dlss.join("nvngx_dlss.dll"), b"stub").unwrap();
        assert_eq!(find_beta_dlss_dir(bare_dlss.path()), Some(bin_dlss));

        // Partial FSR folder without amd_fidelityfx_upscaler_dx12.dll must not pass detection.
        let fsr_home = tempfile::tempdir().unwrap();
        let fsr_dir = fsr_home.path().join("fsr");
        std::fs::create_dir_all(&fsr_dir).unwrap();
        std::fs::write(fsr_dir.join("amd_fidelityfx_loader_dx12.dll"), b"stub").unwrap();
        std::fs::write(fsr_dir.join("amd_fidelityfx_framegeneration_dx12.dll"), b"stub").unwrap();
        assert_eq!(find_beta_fsr_dir(fsr_home.path()), None);
        std::fs::write(fsr_dir.join("amd_fidelityfx_upscaler_dx12.dll"), b"stub").unwrap();
        assert_eq!(find_beta_fsr_dir(fsr_home.path()), Some(fsr_dir));

        assert_eq!(
            parse_nv_profile_output("rafxbeta.exe: profile \"RafxBeta (shader heap)\", shader heap 2048 MiB (0x80000000)"),
            Some(Some(2048))
        );
        assert_eq!(
            parse_nv_profile_output("rafxbeta.exe: in no profile, shader heap not set (the driver's 512 MiB)"),
            Some(None)
        );

        let entries: [(&str, &[u8]); 2] = [
            ("rafxbeta.exe", b"MZ_TEST_EXE"),
            ("shader-replace/heap-2097152/test.dxil", b"DXBC_TEST"),
        ];
        let mut raw = Vec::new();
        raw.extend_from_slice(&(entries.len() as u32).to_le_bytes());
        for (rel, data) in entries {
            raw.extend_from_slice(&(rel.len() as u16).to_le_bytes());
            raw.extend_from_slice(rel.as_bytes());
            raw.extend_from_slice(&(data.len() as u64).to_le_bytes());
            raw.extend_from_slice(data);
        }
        let mut comp = vec![0u8; zlib_rs::compress_bound(raw.len())];
        let (packed, rc) = zlib_rs::compress_slice(&mut comp, &raw, zlib_rs::DeflateConfig::new(6));
        assert_eq!(rc, zlib_rs::ReturnCode::Ok);
        let mut bundle = Vec::new();
        bundle.extend_from_slice(b"RFXB");
        bundle.extend_from_slice(&(raw.len() as u64).to_le_bytes());
        bundle.extend_from_slice(packed);

        let dir = tempfile::tempdir().unwrap();
        unpack_bundle_into(&bundle, dir.path()).unwrap();
        assert_eq!(std::fs::read(dir.path().join("rafxbeta.exe")).unwrap(), b"MZ_TEST_EXE");
        assert_eq!(
            std::fs::read(dir.path().join("shader-replace").join("heap-2097152").join("test.dxil")).unwrap(),
            b"DXBC_TEST"
        );
        assert!(sanitize_bundle_rel("../evil.exe").is_err());

        let env = def.build_env();
        let find = |k: &str| env.iter().find(|(ek, _)| ek == k).map(|(_, v)| v.as_str());
        assert!(find("RAFXBETA_CACHE_DIR").unwrap().contains("RafxBeta"));
        assert!(find("RAFXBETA_DATA_DIR").unwrap().contains("RafxBeta"));
        assert!(find("RAFXBETA_SHADER_REPLACE").unwrap().contains("RafxBeta"));
        assert_eq!(find("RAFXBETA_FRAME_RATE"), Some("60"));
        assert_eq!(find("RAFXBETA_DS_TRIGGERS"), Some("1"));
        assert_eq!(find("RAFXBETA_TRAINER"), Some("1"));
        assert_eq!(find("RAFXBETA_SKIP_INTRO"), None);
        assert_eq!(find("RAFXBETA_DISPLAY_MODE"), None);

        let preload_env = cfg.build_preload_env();
        assert!(preload_env.iter().any(|(k, v)| k == "RAFXBETA_PRELOAD" && v == "1"));
    }
}
