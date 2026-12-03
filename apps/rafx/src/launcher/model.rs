//! Pure settings persistence, CLI argument builder, precompile progress parser, and cache inspection.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Instant;

pub const DEFAULT_LEAVE_OUT_FACE_FIX: &str = "731a39171b568298";
pub const DEFAULT_LEAVE_OUT_SKIP_FACES: &str = "02384a60fda6f2d0,731a39171b568298";
pub const GAME_EXE: &str = "game_scarlett_master.exe";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Play = 0,
    Precompile = 1,
    Downloads = 2,
}

#[derive(Clone, Debug, Default)]
pub struct HardwareInfo {
    pub adapter_name: String,
    pub vram_bytes: u64,
    pub ram_gb: Option<u64>,
}

impl HardwareInfo {
    pub fn vram_mb(&self) -> u64 {
        self.vram_bytes >> 20
    }

    pub fn is_eight_gb(&self) -> bool {
        self.vram_bytes > 0 && self.vram_bytes <= (9000 << 20)
    }

    pub fn is_gtx_legacy(&self) -> bool {
        let up = self.adapter_name.to_ascii_uppercase();
        // Turing GTX 16 (TU116/TU117) supports D3D12 Mesh Shaders; only Pascal/older lack them.
        up.contains("GTX 10") || up.contains("GTX 9") || up.contains("GTX 7") || up.contains("TITAN X")
    }

    pub fn is_amd_gpu(&self) -> bool {
        let up = self.adapter_name.to_ascii_uppercase();
        up.contains("AMD") || up.contains("RADEON")
    }

    pub fn advice(&self) -> Option<String> {
        let low_ram = self.ram_gb.is_some_and(|g| g <= 16);
        let ram_note = if low_ram {
            " · 16 GB RAM: mantenha pagefile automático do Windows ativo"
        } else {
            ""
        };
        if self.is_gtx_legacy() {
            return Some(format!(
                "Aviso: {} não tem Mesh Shaders (mínimo RTX 20 ou RX 6000+){ram_note}",
                self.adapter_name
            ));
        }
        if self.vram_bytes > 0 && self.vram_mb() < 2048 {
            return Some(format!(
                "Vídeo integrado ({} MB VRAM): faltam Mesh Shaders/Barycentrics (pode abrir tela preta/cinza aqui){ram_note}",
                self.vram_mb()
            ));
        }
        if self.is_amd_gpu() && self.vram_mb() >= 2048 {
            return Some(format!(
                "AMD Radeon detectada: use DLSS Off + Frame Gen Off + CAS + Modo Lite/Equilibrado{ram_note}"
            ));
        }
        if self.vram_bytes > 0 && self.vram_mb() <= 6600 {
            return Some(format!(
                "GPU 6 GB detectada: recomendamos o Modo Lite (6 GB / 16 GB) + 30 FPS Real{ram_note}"
            ));
        }
        if low_ram {
            return Some("16 GB RAM detectados: mantenha o arquivo de paginação (pagefile) automático no Windows".to_owned());
        }
        None
    }

    pub fn summary(&self) -> String {
        let gpu = if self.adapter_name.is_empty() {
            "GPU Host".to_owned()
        } else {
            self.adapter_name.clone()
        };
        let ram = self
            .ram_gb
            .map_or_else(|| "? GB RAM".to_owned(), |g| format!("{g} GB RAM"));
        if self.vram_bytes > 0 {
            let profile = if self.vram_mb() <= 6600 {
                "Recomendado: Modo Lite / Series S"
            } else if self.is_eight_gb() {
                "Auto: Series S + 16 MiB Pool"
            } else {
                "Auto: Series X + 30 FPS Real"
            };
            format!("{gpu} · {} MB VRAM · {ram} ({profile})", self.vram_mb())
        } else {
            format!("{gpu} · {ram}")
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct SdkStatus {
    pub d3d12_installed: bool,
    pub dlss_installed: bool,
    pub fsr_installed: bool,
    pub mfg_installed: bool,
    pub mfg_needed: bool,
    pub shaders_mb: u64,
    pub pipelines_mb: u64,
    pub images_mb: u64,
    pub logs_mb: u64,
    pub saves_mb: u64,
    pub known_pipelines_ready: bool,
}

/// Complete launcher configuration mapped cleanly to `rafx-settings.txt` + CLI flags.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LauncherConfig {
    pub game_exe: Option<PathBuf>,
    /// `"auto"` | `"series-s"` | `"series-x"`
    pub console: String,
    /// `"custom"` | `"lite"` | `"ultra"`
    pub preset: String,
    /// `"30"` | `"45"` | `"60"` | `"120"` | `"1000"`
    pub fps: String,
    /// `"1080to1440"` | `"1440"` | `"4k"`
    pub res: String,
    /// `"off"` | `"quality"` | `"balanced"` | `"performance"` | `"ultra-performance"` | `"dlaa"`
    pub dlss: String,
    /// `""` (Auto) | `"m"` | `"j"` | `"k"`
    pub dlss_preset: String,
    /// `"0"` | `"2"` | `"3"` | `"4"` | `"5"` | `"6"`
    pub framegen: String,
    /// `"auto"` | `"dlss"` | `"fsr"` | `"fsr4"`
    pub fg_type: String,
    pub framegen_ready: bool,
    pub face_fix: bool,
    /// `"off"` | `"software"` | `"hardware"`
    pub rt: String,
    /// `""` (Default 0.8) | `"0"` | `"1"`
    pub ambient: String,
    /// `""` (Full) | `"half"` | `"quarter"`
    pub texture_quality: String,
    /// `""` (Off) | `"0.5"` | `"0.8"`
    pub sharpen: String,
    pub fullscreen: bool,
    /// `""` (Auto) | `"1"` | `"0"`
    pub hdr: String,
    pub mnk: bool,
    /// `""` (Auto) | `"xbox"` | `"ps"`
    pub prompts: String,
    pub auto_launch_after_precompile: bool,
    /// Preserves any unrecognized custom keys in `rafx-settings.txt`.
    pub extra: BTreeMap<String, String>,
}

impl Default for LauncherConfig {
    fn default() -> Self {
        Self {
            game_exe: None,
            console: "auto".to_owned(),
            preset: "custom".to_owned(),
            fps: "30".to_owned(),
            res: "1440".to_owned(),
            dlss: "quality".to_owned(),
            dlss_preset: "".to_owned(),
            framegen: "0".to_owned(),
            fg_type: "auto".to_owned(),
            framegen_ready: false,
            face_fix: true,
            rt: "off".to_owned(),
            ambient: "".to_owned(),
            texture_quality: "".to_owned(),
            sharpen: "".to_owned(),
            fullscreen: true,
            hdr: "".to_owned(),
            mnk: true,
            prompts: "".to_owned(),
            auto_launch_after_precompile: true,
            extra: BTreeMap::new(),
        }
    }
}

impl LauncherConfig {
    pub fn game_dir(&self) -> Option<PathBuf> {
        self.game_exe
            .as_ref()
            .and_then(|p| p.parent())
            .map(Path::to_path_buf)
    }

    pub fn from_files(settings_text: &str, launcher_text: &str) -> Self {
        let mut cfg = Self::default();
        let mut map = BTreeMap::<String, String>::new();
        for (k, v) in parse_kv(settings_text) {
            map.insert(k, v);
        }
        let take = |map: &mut BTreeMap<String, String>, key: &str| map.remove(key);

        let _ = take(&mut map, "RAFX_MENU_ULTRA");
        let _ = take(&mut map, crate::play::SETTINGS_VERSION_KEY);
        if let Some(v) = take(&mut map, "RAFX_MENU_CONSOLE")
            && matches!(v.as_str(), "series-s" | "series-x")
        {
            cfg.console = v;
        }
        if let Some(v) = take(&mut map, "RAFX_MENU_PRESET")
            && matches!(v.as_str(), "custom" | "lite" | "ultra")
        {
            cfg.preset = v;
        }
        if let Some(v) = take(&mut map, "RAFX_MENU_FPS")
            && v.parse::<u32>().is_ok()
        {
            cfg.fps = v;
        }
        if let Some(v) = take(&mut map, "RAFX_MENU_RES")
            && matches!(v.as_str(), "1080to1440" | "1440" | "4k")
        {
            cfg.res = v;
        }
        if let Some(v) = take(&mut map, "RAFX_MENU_DLSS")
            && !v.is_empty()
        {
            cfg.dlss = v;
        }
        if let Some(v) = take(&mut map, "RAFX_DLSS_PRESET") {
            cfg.dlss_preset = v.to_ascii_lowercase();
        }
        if let Some(v) = take(&mut map, "RAFX_MENU_FRAMEGEN")
            && matches!(v.as_str(), "0" | "2" | "3" | "4" | "5" | "6")
        {
            cfg.framegen = v;
        }
        if let Some(v) = take(&mut map, "RAFX_MENU_FG_TYPE")
            && matches!(v.as_str(), "auto" | "dlss" | "fsr" | "fsr4")
        {
            cfg.fg_type = v;
        }
        if let Some(v) = take(&mut map, "RAFX_LEAVE_OUT") {
            cfg.face_fix = !v.contains("02384a60fda6f2d0");
        }
        if let Some(v) = take(&mut map, "RAFX_MENU_RT")
            && matches!(v.as_str(), "off" | "software" | "hardware")
        {
            cfg.rt = v;
        }
        if let Some(v) = take(&mut map, "RAFX_AMBIENT") {
            cfg.ambient = v;
        }
        if let Some(v) = take(&mut map, "RAFX_TEXTURE_QUALITY") {
            cfg.texture_quality = v;
        }
        if let Some(v) = take(&mut map, "RAFX_SHARPEN") {
            cfg.sharpen = v;
        }
        if let Some(v) = take(&mut map, "RAFX_FULLSCREEN") {
            cfg.fullscreen = v != "0";
        }
        if let Some(v) = take(&mut map, "RAFX_HDR") {
            cfg.hdr = v;
        }
        if let Some(v) = take(&mut map, "RAFX_MNK") {
            cfg.mnk = v == "1";
        }
        if let Some(v) = take(&mut map, "RAFX_PROMPTS") {
            cfg.prompts = v;
        }
        cfg.extra = map;

        for (k, v) in parse_kv(launcher_text) {
            match k.as_str() {
                "GAME_EXE" if !v.is_empty() => cfg.game_exe = Some(PathBuf::from(v)),
                "FRAMEGEN_READY" => cfg.framegen_ready = v == "1",
                "AUTO_LAUNCH" => cfg.auto_launch_after_precompile = v != "0",
                _ => {}
            }
        }
        cfg
    }

    pub fn to_settings_text(&self) -> String {
        let mut out = BTreeMap::<String, String>::new();
        for (k, v) in &self.extra {
            out.insert(k.clone(), v.clone());
        }
        if self.console != "auto" {
            out.insert("RAFX_MENU_CONSOLE".to_owned(), self.console.clone());
        }
        out.insert("RAFX_MENU_PRESET".to_owned(), self.preset.clone());
        out.insert(
            "RAFX_MENU_ULTRA".to_owned(),
            if self.preset == "ultra" { "1" } else { "0" }.to_owned(),
        );
        out.insert("RAFX_MENU_FPS".to_owned(), self.fps.clone());
        out.insert("RAFX_MENU_RES".to_owned(), self.res.clone());
        out.insert("RAFX_MENU_DLSS".to_owned(), self.dlss.clone());
        out.insert("RAFX_DLSS_PRESET".to_owned(), self.dlss_preset.clone());
        out.insert("RAFX_MENU_FRAMEGEN".to_owned(), self.framegen.clone());
        out.insert("RAFX_MENU_FG_TYPE".to_owned(), self.fg_type.clone());
        out.insert(
            "RAFX_LEAVE_OUT".to_owned(),
            if self.face_fix {
                DEFAULT_LEAVE_OUT_FACE_FIX
            } else {
                DEFAULT_LEAVE_OUT_SKIP_FACES
            }
            .to_owned(),
        );
        out.insert("RAFX_MENU_RT".to_owned(), self.rt.clone());
        for (k, v) in [
            ("RAFX_AMBIENT", self.ambient.as_str()),
            ("RAFX_TEXTURE_QUALITY", self.texture_quality.as_str()),
            ("RAFX_SHARPEN", self.sharpen.as_str()),
            ("RAFX_HDR", self.hdr.as_str()),
            ("RAFX_PROMPTS", self.prompts.as_str()),
        ] {
            if !v.is_empty() {
                out.insert(k.to_owned(), v.to_owned());
            }
        }
        out.insert(
            "RAFX_FULLSCREEN".to_owned(),
            if self.fullscreen { "1" } else { "0" }.to_owned(),
        );
        out.insert("RAFX_MNK".to_owned(), if self.mnk { "1" } else { "0" }.to_owned());
        out.insert(
            crate::play::SETTINGS_VERSION_KEY.to_owned(),
            crate::play::SETTINGS_VERSION.to_string(),
        );

        let mut text = String::from("# Saved by Rafx Launcher\r\n");
        for (k, v) in out {
            text.push_str(&format!("{k}={v}\r\n"));
        }
        text
    }

    pub fn to_launcher_text(&self) -> String {
        let game = self
            .game_exe
            .as_ref()
            .map_or_else(String::new, |p| p.to_string_lossy().into_owned());
        format!(
            "# Rafx Launcher local preferences\r\nGAME_EXE={game}\r\nFRAMEGEN_READY={}\r\nAUTO_LAUNCH={}\r\n",
            u8::from(self.framegen_ready),
            u8::from(self.auto_launch_after_precompile)
        )
    }

    pub fn apply_preset(&mut self, preset: &str) {
        for stale in [
            "RAFX_VRAM_BUDGET_MB",
            "RAFX_CARD_ROOM_FOR_TARGETS_MB",
            "RAFX_TEXTURE_SOFT_MB",
            "RAFX_TEXTURE_KEEP_PERCENT",
            "RAFX_TEXTURE_ROOM_PERCENT",
            "RAFX_CARD_BUFFERS_MB",
            "RAFX_MEMORY_CARD_MB",
            "RAFX_MENU_S_RES",
            "RAFX_MENU_S_OUT",
        ] {
            self.extra.remove(stale);
        }
        self.preset = preset.to_owned();
        let keep_off = self.dlss == "off";
        match preset {
            "lite" => {
                self.console = "series-s".to_owned();
                self.fps = "30".to_owned();
                self.res = "1080to1440".to_owned();
                self.dlss = if keep_off { "off" } else { "performance" }.to_owned();
                self.framegen = "0".to_owned();
                self.framegen_ready = false;
                self.rt = "off".to_owned();
                // Keep default indirect lighting (0.8 + air) so indoor probes do not break into tile blocks.
                self.ambient.clear();
                self.texture_quality = "half".to_owned();
                self.sharpen = "0.5".to_owned();
                self.face_fix = true;
            }
            "ultra" => {
                self.console = "series-s".to_owned();
                self.fps = "30".to_owned();
                self.res = "1080to1440".to_owned();
                self.dlss = if keep_off { "off" } else { "performance" }.to_owned();
                self.framegen = "0".to_owned();
                self.framegen_ready = false;
                self.rt = "off".to_owned();
                self.ambient = "0".to_owned();
                self.texture_quality = "low".to_owned();
                self.face_fix = true;
            }
            _ => {
                self.console = "auto".to_owned();
                self.fps = "30".to_owned();
                self.res = "1440".to_owned();
                self.dlss = if keep_off { "off" } else { "quality" }.to_owned();
                self.rt = "off".to_owned();
                self.ambient.clear();
                self.texture_quality.clear();
                self.face_fix = true;
            }
        }
    }

    pub fn build_play_args(&self, skip_first_start_preload: bool) -> Vec<String> {
        let mut args = vec!["play".to_owned()];
        if let Some(exe) = &self.game_exe {
            args.push(exe.to_string_lossy().into_owned());
        }
        match self.console.as_str() {
            "series-s" => args.push("--series-s".to_owned()),
            "series-x" => args.push("--series-x".to_owned()),
            _ => {}
        }
        args.extend([
            "--res".to_owned(),
            self.res.clone(),
            "--dlss".to_owned(),
            self.dlss.clone(),
            "--fg-type".to_owned(),
            self.fg_type.clone(),
            "--fps".to_owned(),
            self.fps.clone(),
        ]);
        if self.framegen != "0" {
            args.extend(["--framegen".to_owned(), self.framegen.clone()]);
        } else if self.framegen_ready {
            args.push("--framegen-ready".to_owned());
        } else {
            args.push("--no-framegen-ready".to_owned());
        }
        if skip_first_start_preload {
            args.extend(["--set".to_owned(), "RAFX_FIRST_START_PRELOAD=0".to_owned()]);
        }
        args
    }

    pub fn build_prepare_image_args(&self) -> Option<Vec<String>> {
        let exe = self.game_exe.as_ref()?;
        let console = if self.console == "series-s" {
            "series-s"
        } else {
            "series-x"
        };
        Some(vec![
            "run".to_owned(),
            exe.to_string_lossy().into_owned(),
            "--console".to_owned(),
            console.to_owned(),
        ])
    }

    pub fn build_preload_args(&self) -> Option<Vec<String>> {
        let dir = self.game_dir()?;
        Some(vec![
            "preload".to_owned(),
            dir.to_string_lossy().into_owned(),
            "--all".to_owned(),
        ])
    }
}

fn parse_kv(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|line| {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                return None;
            }
            let (k, v) = trimmed.split_once('=')?;
            Some((k.trim().to_owned(), v.trim().to_owned()))
        })
        .collect()
}

/// Real-time background precompilation state mapped to a clean 0..100 % scale:
/// - Phase 1 (0..10 %): Translating title image (`rafx run`)
/// - Phase 2 (10..60 %): Translating & caching shaders (`rafx preload` step 1)
/// - Phase 3 (60..90 %): Compiling host compute/known PSOs (`rafx preload` step 2)
/// - Phase 4 (90..100 %): Packing `host-pipelines.bin` library (`rafx preload` step 3)
#[derive(Clone, Debug)]
pub struct PrecompileState {
    pub active: bool,
    pub finished: bool,
    pub failed: Option<String>,
    /// 0: Idle, 1: Image prepare, 2: Shader translate, 3: Pipeline build, 4: Library save
    pub phase: u8,
    pub overall_pct: f32,
    pub shaders_cached: u64,
    pub file_done: u64,
    pub file_total: u64,
    pub bytes_pct: u64,
    pub pipe_done: u64,
    pub pipe_total: u64,
    pub lib_done: u64,
    pub lib_total: u64,
    pub step_since: Option<Instant>,
    pub stage_label: String,
    pub detail_label: String,
}

impl Default for PrecompileState {
    fn default() -> Self {
        Self {
            active: false,
            finished: false,
            failed: None,
            phase: 0,
            overall_pct: 0.0,
            shaders_cached: 0,
            file_done: 0,
            file_total: 0,
            bytes_pct: 0,
            pipe_done: 0,
            pipe_total: 0,
            lib_done: 0,
            lib_total: 0,
            step_since: None,
            stage_label: "Pronto para pré-compilar em segundo plano".to_owned(),
            detail_label: "Traduz imagem do jogo, shaders DXIL e pipelines para %LOCALAPPDATA%\\Rafx.".to_owned(),
        }
    }
}

impl PrecompileState {
    pub fn start(&mut self) {
        *self = Self::default();
        self.active = true;
        self.phase = 1;
        self.overall_pct = 2.0;
        self.step_since = Some(Instant::now());
        self.stage_label = "Etapa 1/4: Carregando e traduzindo imagem do jogo...".to_owned();
        self.detail_label = "Preparando módulos PE para %LOCALAPPDATA%\\Rafx\\cache\\images".to_owned();
    }

    pub fn on_image_prepared(&mut self) {
        self.phase = 2;
        self.overall_pct = self.overall_pct.max(10.0);
        self.step_since = Some(Instant::now());
        self.stage_label = "Etapa 2/4: Gerando e traduzindo shaders (DXIL)...".to_owned();
        self.detail_label = "Escaneando arquivos do jogo em segundo plano...".to_owned();
    }

    pub fn parse_line(&mut self, line: &str) {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            return;
        }
        // Step 1 format: `25000 shaders in the cache, file 812 of 2410 (33 %, 41 % of bytes), 173 s`
        if let Some((left, rest)) = trimmed.split_once(" shaders in the cache, file ") {
            if self.phase != 2 {
                self.phase = 2;
                self.step_since = Some(Instant::now());
            }
            if let Ok(n) = left.trim().parse::<u64>() {
                self.shaders_cached = n;
            }
            if let Some((done, total)) = parse_of(rest) {
                self.file_done = done;
                self.file_total = total;
            }
            let file_pct = (self.file_done * 100).checked_div(self.file_total).unwrap_or(0);
            self.bytes_pct = extract_pct_before(trimmed, "% of bytes").unwrap_or(file_pct);
            let frac = if self.file_total > 0 {
                (self.bytes_pct.max(file_pct) as f32 / 100.0).clamp(0.0, 1.0)
            } else {
                0.0
            };
            self.overall_pct = (10.0 + frac * 50.0).max(self.overall_pct);
            self.stage_label = "Etapa 2/4: Traduzindo Shaders DXIL...".to_owned();
            self.detail_label = format!(
                "{} shaders no cache · arquivo {}/{} ({}% dos bytes)",
                self.shaders_cached, self.file_done, self.file_total, self.bytes_pct
            );
            return;
        }
        // End of shader translation step: `42000 shaders in the cache, 0 do not translate, 18 s`
        if let Some((left, _)) = trimmed.split_once(" shaders in the cache, ") {
            if let Ok(n) = left.trim().parse::<u64>() {
                self.shaders_cached = n;
                self.overall_pct = self.overall_pct.max(60.0);
                self.detail_label = format!("{n} shaders verificados e salvos em %LOCALAPPDATA%\\Rafx!");
            }
            return;
        }
        // Step 2 start: `... pipelines known, ... ; 62500 to make, 10 processes`
        if trimmed.contains(" pipelines known, ") {
            self.phase = 3;
            self.step_since = Some(Instant::now());
            self.pipe_done = 0;
            self.pipe_total = number_before(trimmed, " to make").unwrap_or(0);
            self.overall_pct = self.overall_pct.max(60.0);
            self.stage_label = "Etapa 3/4: Compilando Pipelines (PSOs) na GPU...".to_owned();
            self.detail_label = if self.pipe_total == 0 {
                "Todos os pipelines já estão compilados no driver!".to_owned()
            } else {
                format!("0 de {} pipelines pendentes para pré-compilação", self.pipe_total)
            };
            return;
        }
        // Step 3 start: `host pipeline library: making ... pipelines` or `into the pipeline library: N pipelines`
        if trimmed.starts_with("host pipeline library: making ") || trimmed.starts_with("into the pipeline library: ") {
            self.phase = 4;
            self.step_since = Some(Instant::now());
            self.lib_done = 0;
            self.lib_total = number_before(trimmed, " pipelines").unwrap_or(0);
            self.overall_pct = self.overall_pct.max(90.0);
            self.stage_label = "Etapa 4/4: Empacotando Biblioteca de Pipelines...".to_owned();
            self.detail_label = format!("0 de {} pipelines na biblioteca Rafx", self.lib_total);
            return;
        }
        if let Some((done, total)) = parse_of(trimmed)
            && trimmed.split_once(" of ").is_some_and(|(a, _)| a.trim().bytes().all(|b| b.is_ascii_digit()))
        {
            if trimmed.contains(" in the library") {
                self.phase = 4;
                self.lib_done = done;
                self.lib_total = total;
                let frac = if total > 0 { (done as f32 / total as f32).clamp(0.0, 1.0) } else { 1.0 };
                self.overall_pct = (90.0 + frac * 9.0).max(self.overall_pct);
                self.detail_label = format!("{done} de {total} pipelines salvos em host-pipelines.bin");
            } else {
                self.phase = 3;
                self.pipe_done = done;
                self.pipe_total = total;
                let frac = if total > 0 { (done as f32 / total as f32).clamp(0.0, 1.0) } else { 1.0 };
                self.overall_pct = (60.0 + frac * 30.0).max(self.overall_pct);
                self.detail_label = format!("{done} de {total} pipelines compilados no cache NVIDIA/AMD");
            }
        }
    }

    pub fn finish(&mut self, error: Option<String>) {
        self.active = false;
        match error {
            None => {
                self.finished = true;
                self.failed = None;
                self.overall_pct = 100.0;
                self.stage_label = "100% Concluído — Jogo & Shaders prontos!".to_owned();
                self.detail_label = format!(
                    "{} shaders em cache + biblioteca pronta em %LOCALAPPDATA%\\Rafx",
                    self.shaders_cached
                );
            }
            Some(why) => {
                self.finished = false;
                self.failed = Some(why.clone());
                self.stage_label = "Pré-compilação interrompida".to_owned();
                self.detail_label = why;
            }
        }
    }
}

fn parse_of(line: &str) -> Option<(u64, u64)> {
    let (left, right) = line.split_once(" of ")?;
    let done: u64 = left.trim().parse().ok()?;
    let total_str: String = right.chars().take_while(char::is_ascii_digit).collect();
    let total: u64 = total_str.parse().ok()?;
    Some((done, total))
}

fn number_before(line: &str, needle: &str) -> Option<u64> {
    let at = line.find(needle)?;
    let prefix = line[..at].trim_end();
    let digits: String = prefix.chars().rev().take_while(char::is_ascii_digit).collect();
    digits.chars().rev().collect::<String>().parse().ok()
}

fn extract_pct_before(line: &str, needle: &str) -> Option<u64> {
    let at = line.find(needle)?;
    let prefix = line[..at].trim_end();
    let digits: String = prefix.chars().rev().take_while(char::is_ascii_digit).collect();
    digits.chars().rev().collect::<String>().parse().ok()
}

pub fn home_dir() -> PathBuf {
    if let Some(home) = rafx_core::config::home_override() {
        return home;
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty()) {
        return PathBuf::from(local).join("Rafx");
    }
    PathBuf::from("Rafx")
}

pub fn settings_file() -> PathBuf {
    home_dir().join("rafx-settings.txt")
}

pub fn launcher_file() -> PathBuf {
    home_dir().join("rafx-launcher.txt")
}

pub fn load_config() -> LauncherConfig {
    let s = std::fs::read_to_string(settings_file()).unwrap_or_default();
    let l = std::fs::read_to_string(launcher_file()).unwrap_or_default();
    LauncherConfig::from_files(&s, &l)
}

pub fn save_config(cfg: &LauncherConfig) -> std::io::Result<()> {
    let dir = home_dir();
    std::fs::create_dir_all(&dir)?;
    std::fs::write(settings_file(), cfg.to_settings_text())?;
    std::fs::write(launcher_file(), cfg.to_launcher_text())?;
    Ok(())
}

pub fn dir_size_mb(dir: &Path) -> u64 {
    fn sum(p: &Path) -> u64 {
        let Ok(rd) = std::fs::read_dir(p) else { return 0 };
        let mut total = 0u64;
        for entry in rd.flatten() {
            let path = entry.path();
            if entry.file_type().is_ok_and(|t| t.is_dir()) {
                total = total.saturating_add(sum(&path));
            } else if let Ok(meta) = entry.metadata() {
                total = total.saturating_add(meta.len());
            }
        }
        total
    }
    sum(dir) >> 20
}

pub fn inspect_sdks(exe_dir: &Path, hw: &HardwareInfo) -> SdkStatus {
    let home = home_dir();
    let cache = rafx_core::Config::load()
        .map(|c| c.cache_dir)
        .unwrap_or_else(|_| home.join("cache"));
    let data = rafx_core::Config::load()
        .map(|c| c.data_dir)
        .unwrap_or_else(|_| home.join("data"));

    let d3d12_installed = exe_dir.join("D3D12").join("D3D12Core.dll").is_file();
    let dlss_candidates = [
        home.join("nvidia-sdk").join("Streamline").join("bin").join("x64"),
        exe_dir.join("nvidia-sdk").join("Streamline").join("bin").join("x64"),
        exe_dir.to_path_buf(),
    ];
    let dlss_installed = dlss_candidates
        .iter()
        .any(|d| d.join("sl.interposer.dll").is_file());

    let fsr_candidates = [
        home.join("amd-fidelityfx"),
        exe_dir.join("fidelityfx"),
        exe_dir.join("amd-sdk"),
        exe_dir.to_path_buf(),
    ];
    let fsr_installed = fsr_candidates
        .iter()
        .any(|d| d.join("amd_fidelityfx_dx12.dll").is_file());

    let mfg_installed = home.join("mfg-unlocker").join("MFGUnlocker.dll").is_file();
    let up = hw.adapter_name.to_ascii_uppercase();
    let mfg_needed = up.contains("RTX 20") || up.contains("RTX 30");

    SdkStatus {
        d3d12_installed,
        dlss_installed,
        fsr_installed,
        mfg_installed,
        mfg_needed,
        shaders_mb: dir_size_mb(&cache.join("shaders")),
        pipelines_mb: dir_size_mb(&cache.join("pipelines")),
        images_mb: dir_size_mb(&cache.join("images")),
        logs_mb: dir_size_mb(&home.join("logs")),
        saves_mb: dir_size_mb(&data.join("saves")),
        known_pipelines_ready: cache.join("pipelines").join("known-pipelines.bin").is_file(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launcher_config_roundtrips_settings_and_preserves_custom_keys() {
        let mut extra = BTreeMap::new();
        extra.insert("RAFX_CUSTOM_TEST".to_owned(), "42".to_owned());
        let cfg = LauncherConfig {
            game_exe: Some(PathBuf::from(r"D:\Games\Americas\game_scarlett_master.exe")),
            console: "series-s".to_owned(),
            fps: "30".to_owned(),
            dlss: "balanced".to_owned(),
            dlss_preset: "k".to_owned(),
            framegen: "2".to_owned(),
            fg_type: "fsr".to_owned(),
            face_fix: true,
            rt: "software".to_owned(),
            extra,
            ..Default::default()
        };

        let settings_text = cfg.to_settings_text();
        let launcher_text = cfg.to_launcher_text();
        let loaded = LauncherConfig::from_files(&settings_text, &launcher_text);

        assert_eq!(loaded, cfg);
        assert!(settings_text.contains("RAFX_LEAVE_OUT=731a39171b568298"));
        assert!(settings_text.contains("RAFX_MENU_FPS=30"));
        assert!(settings_text.contains("RAFX_CUSTOM_TEST=42"));
    }

    #[test]
    fn play_args_encode_console_fps_upscaler_and_framegen() {
        let cfg = LauncherConfig {
            game_exe: Some(PathBuf::from(r"C:\Game\game_scarlett_master.exe")),
            console: "series-x".to_owned(),
            framegen: "2".to_owned(),
            fg_type: "dlss".to_owned(),
            ..Default::default()
        };
        let args = cfg.build_play_args(true);
        assert_eq!(args[0], "play");
        assert!(args.contains(&"--series-x".to_owned()));
        assert!(args.contains(&"30".to_owned()));
        assert!(args.contains(&"--framegen".to_owned()));
        assert!(args.contains(&"2".to_owned()));
        assert!(args.contains(&"RAFX_FIRST_START_PRELOAD=0".to_owned()));
    }

    #[test]
    fn precompile_state_tracks_percentages_across_all_four_phases() {
        let mut st = PrecompileState::default();
        st.start();
        assert!((st.overall_pct - 2.0).abs() < 0.01);

        st.on_image_prepared();
        assert_eq!(st.phase, 2);
        assert!(st.overall_pct >= 10.0);

        st.parse_line("15000 shaders in the cache, file 500 of 1000 (50 %, 50 % of bytes), 22 s");
        assert_eq!(st.shaders_cached, 15000);
        assert!((st.overall_pct - 35.0).abs() < 0.1);

        st.parse_line("80000 pipelines known, 80000 to make, 8 processes");
        assert_eq!(st.phase, 3);
        assert_eq!(st.pipe_total, 80000);

        st.parse_line("40000 of 80000, 50 s");
        assert!((st.overall_pct - 75.0).abs() < 0.1);

        st.parse_line("into the pipeline library: 2000 pipelines (loading and slow ones), 8 threads");
        assert_eq!(st.phase, 4);

        st.parse_line("1000 of 2000 in the library, 4 s");
        assert!((st.overall_pct - 94.5).abs() < 0.1);

        st.finish(None);
        assert_eq!(st.overall_pct, 100.0);
        assert!(st.finished);
    }

    #[test]
    fn apply_preset_lite_clears_stale_memory_and_sets_6gb_profile() {
        let mut cfg = LauncherConfig::default();
        cfg.extra.insert("RAFX_VRAM_BUDGET_MB".to_owned(), "6144".to_owned());
        cfg.framegen = "4".to_owned();
        cfg.framegen_ready = true;
        cfg.apply_preset("lite");

        assert_eq!(cfg.preset, "lite");
        assert_eq!(cfg.console, "series-s");
        assert_eq!(cfg.framegen, "0");
        assert!(!cfg.framegen_ready);
        assert_eq!(cfg.texture_quality, "half");
        assert!(cfg.face_fix);
        assert!(cfg.ambient.is_empty());
        assert!(!cfg.extra.contains_key("RAFX_VRAM_BUDGET_MB"));

        let saved = cfg.to_settings_text();
        assert!(saved.contains("RAFX_MENU_SETTINGS_VERSION=2"));
        assert!(!saved.contains("RAFX_HDR="));
        assert!(!saved.contains("RAFX_AMBIENT="));

        let gtx1660s = HardwareInfo {
            adapter_name: "NVIDIA GeForce GTX 1660 SUPER".to_owned(),
            vram_bytes: 6144 << 20,
            ram_gb: Some(16),
        };
        assert!(!gtx1660s.is_gtx_legacy());
        let gtx1060 = HardwareInfo {
            adapter_name: "NVIDIA GeForce GTX 1060 6GB".to_owned(),
            vram_bytes: 6144 << 20,
            ram_gb: Some(16),
        };
        assert!(gtx1060.is_gtx_legacy());

        let reloaded = LauncherConfig::from_files(&saved, "");
        assert_eq!(reloaded.preset, "lite");
        assert_eq!(reloaded.texture_quality, "half");
        assert!(!reloaded.extra.contains_key("RAFX_MENU_SETTINGS_VERSION"));
    }
}
