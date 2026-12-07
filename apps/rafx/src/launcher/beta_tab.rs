//! GDI rendering for the Launcher's isolated `4. Beta (Instável)` tab (`RafxBeta`, base v1.1.6).

use super::*;

pub(super) fn paint_beta_tab(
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

    // 1. Warning / Isolation Status Header Card
    let banner_h = s(96);
    fill_round_card(
        dc,
        RECT { left: pad_l, top: y, right: pad_l + full_w, bottom: y + banner_h },
        scale(12, dpi),
        colors::CARD_ALT,
        colors::AMBER,
        1,
    );
    draw_text(
        dc,
        "ÁREA DE TESTES — BETA (INSTÁVEL)  ·  Base v1.1.6 (Isolado do Rafx Estável)",
        RECT { left: pad_l + s(14), top: y + s(8), right: pad_l + full_w - s(14), bottom: y + s(30) },
        14,
        700,
        colors::AMBER,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
        dpi,
        false,
    );
    let iso_line = format!(
        "Pasta separada: {}   ·   Binário: {}   ·   D3D12 1.620.2: {}",
        beta_home_dir().display(),
        if st.beta_status.bin_ready {
            if st.beta_status.embedded_ready {
                "Embutido e Sincronizado ✓"
            } else {
                "Sincronizado ✓"
            }
        } else if st.beta_status.embedded_ready {
            "Embutido ✓ (auto-extrai ao clicar)"
        } else if st.beta_status.source_exe.is_some() && st.beta_status.source_shaders.is_some() {
            "Pronto para sincronizar"
        } else {
            "Não compilado"
        },
        if st.beta_status.d3d12_installed { "Instalado ✓" } else { "Auto-download ao abrir" }
    );
    draw_text(
        dc,
        &iso_line,
        RECT { left: pad_l + s(14), top: y + s(33), right: pad_l + full_w - s(14), bottom: y + s(54) },
        12,
        600,
        colors::TEXT,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
        dpi,
        true,
    );
    let stats_line = format!(
        "Cache Beta: {} MB   ·   Saves Beta: {} MB   ·   Logs Beta: {} MB   ·   Zero compartilhamento com %LOCALAPPDATA%\\Rafx",
        st.beta_status.cache_mb, st.beta_status.saves_mb, st.beta_status.logs_mb
    );
    draw_text(
        dc,
        &stats_line,
        RECT { left: pad_l + s(14), top: y + s(58), right: pad_l + full_w - s(14), bottom: y + s(82) },
        11,
        400,
        colors::MINT,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
        dpi,
        false,
    );
    y += banner_h + s(10);

    // 2. Game Path & Beta Runtime Card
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
        "Executável do Jogo para Teste Beta (game_scarlett_master.exe)",
        RECT { left: pad_l + s(14), top: y + s(10), right: pad_l + full_w - s(396), bottom: y + s(30) },
        13,
        600,
        colors::PINK,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
        dpi,
        false,
    );
    let path_str = st.beta_cfg.game_exe.as_ref().map_or_else(
        || "Nenhum jogo selecionado — clique em Procurar Jogo...".to_owned(),
        |p| p.to_string_lossy().into_owned(),
    );
    draw_text(
        dc,
        &path_str,
        RECT { left: pad_l + s(14), top: y + s(36), right: pad_l + full_w - s(396), bottom: y + s(62) },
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
        RECT { left: pad_l + full_w - s(386), top: y + s(20), right: pad_l + full_w - s(258), bottom: y + s(54) },
        "Auto-Detectar",
        Action::BetaAutoDetectGame,
        BtnStyle::Normal,
        dpi,
    );
    draw_button(
        dc,
        st,
        RECT { left: pad_l + full_w - s(248), top: y + s(20), right: pad_l + full_w - s(134), bottom: y + s(54) },
        "Procurar...",
        Action::BetaPickGame,
        BtnStyle::Normal,
        dpi,
    );
    draw_button(
        dc,
        st,
        RECT { left: pad_l + full_w - s(124), top: y + s(20), right: pad_l + full_w - s(14), bottom: y + s(54) },
        "Sincronizar",
        Action::BetaSync,
        BtnStyle::Active,
        dpi,
    );
    y += game_h + s(10);

    // 2.5. NVIDIA Shader Heap (nv-profile) & Recommended 8-12 GB Launch Card (Series S + stream_budget 2500)
    let fix_h = s(92);
    fill_round_card(
        dc,
        RECT { left: pad_l, top: y, right: pad_l + full_w, bottom: y + fix_h },
        scale(12, dpi),
        colors::CARD_ALT,
        colors::PINK,
        1,
    );
    let heap_status = match st.beta_status.nv_heap_mb {
        Some(Some(mb)) if mb >= 1024 => format!("NVIDIA Shader Heap: {mb} MiB ✓ (Fix 0x887A0005 aplicado)"),
        Some(_) => "NVIDIA Shader Heap: 512 MiB padrão (clique em 2048 ou 1024 MB Admin para evitar 0x887A0005)".to_owned(),
        None => "NVIDIA Shader Heap: GPU não NVIDIA ou driver sem NVAPI (Modo Series S + Stream 2500 pronto)".to_owned(),
    };
    draw_text(
        dc,
        "Estabilidade NVIDIA (Perfil 'RafxBeta (shader heap)') & Modo 8–12 GB (Series S + Stream 2500)",
        RECT { left: pad_l + s(14), top: y + s(8), right: pad_l + full_w - s(14), bottom: y + s(27) },
        13,
        700,
        colors::PINK,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
        dpi,
        false,
    );
    draw_text(
        dc,
        &heap_status,
        RECT { left: pad_l + s(14), top: y + s(28), right: pad_l + full_w - s(14), bottom: y + s(46) },
        11,
        600,
        if matches!(st.beta_status.nv_heap_mb, Some(Some(mb)) if mb >= 1024) {
            colors::MINT
        } else {
            colors::AMBER
        },
        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
        dpi,
        false,
    );
    let row_gap = s(8);
    let play_w = s(226);
    draw_button(
        dc,
        st,
        RECT { left: pad_l + s(14), top: y + s(51), right: pad_l + s(14) + play_w, bottom: y + s(82) },
        if st.game_running {
            "Beta em Execução ♥"
        } else {
            "▶ Jogar Beta (v1.1.6 Limpo)"
        },
        Action::BetaLaunch,
        BtnStyle::Primary,
        dpi,
    );
    draw_button(
        dc,
        st,
        RECT { left: pad_l + s(14) + play_w + row_gap, top: y + s(51), right: pad_l + s(14) + play_w + row_gap + s(188), bottom: y + s(82) },
        "NVIDIA Heap 2048 MB",
        Action::BetaNvProfile(2048),
        btn_style(matches!(st.beta_status.nv_heap_mb, Some(Some(2048))), false),
        dpi,
    );
    draw_button(
        dc,
        st,
        RECT { left: pad_l + s(14) + play_w + row_gap * 2 + s(188), top: y + s(51), right: pad_l + s(14) + play_w + row_gap * 2 + s(350), bottom: y + s(82) },
        "Heap 1024 MB (8 GB)",
        Action::BetaNvProfile(1024),
        btn_style(matches!(st.beta_status.nv_heap_mb, Some(Some(1024))), false),
        dpi,
    );
    draw_button(
        dc,
        st,
        RECT { left: pad_l + s(14) + play_w + row_gap * 3 + s(350), top: y + s(51), right: pad_l + full_w - s(14), bottom: y + s(82) },
        "Series S + Stream 2500",
        Action::BetaLaunchRecommended,
        BtnStyle::Active,
        dpi,
    );
    y += fix_h + s(10);

    // 3. RafxBeta Configuration Card (empty defaults = identical to launch.ps1 + options.ini)
    let b = &st.beta_cfg;
    let console_row = [
        ("Console: Padrão", Action::BetaSetConsole(""), b.console.is_empty()),
        ("Series X", Action::BetaSetConsole("series-x"), b.console == "series-x"),
        ("Series S (8–12GB)", Action::BetaSetConsole("series-s"), b.console == "series-s"),
        ("Stream: Padrão", Action::BetaSetStreamBudget(""), b.stream_budget.is_empty()),
        ("2000 MB", Action::BetaSetStreamBudget("2000"), b.stream_budget == "2000"),
        ("2500 MB (Rec.)", Action::BetaSetStreamBudget("2500"), b.stream_budget == "2500"),
        ("3000 MB", Action::BetaSetStreamBudget("3000"), b.stream_budget == "3000"),
    ];
    let fps_disp_row = [
        ("60 FPS (Orig.)", Action::BetaSetFps("60"), b.fps == "60" || b.fps.is_empty()),
        ("40 FPS", Action::BetaSetFps("40"), b.fps == "40"),
        ("30 FPS", Action::BetaSetFps("30"), b.fps == "30"),
        ("Janela: Padrão", Action::BetaSetDisplay(""), b.display_mode.is_empty()),
        ("Sem Borda", Action::BetaSetDisplay("borderless"), b.display_mode == "borderless"),
        ("Tela Cheia", Action::BetaSetDisplay("fullscreen"), b.display_mode == "fullscreen"),
        ("Janela", Action::BetaSetDisplay("windowed"), b.display_mode == "windowed"),
    ];
    let res_row = [
        ("Res. Padrão", Action::BetaSetRes(""), b.resolution.is_empty()),
        ("720p", Action::BetaSetRes("1280x720"), b.resolution == "1280x720"),
        ("1080p", Action::BetaSetRes("1920x1080"), b.resolution == "1920x1080"),
        ("1440p", Action::BetaSetRes("2560x1440"), b.resolution == "2560x1440"),
        ("4K", Action::BetaSetRes("3840x2160"), b.resolution == "3840x2160"),
    ];
    let up_row = [
        ("Upscaler: Menu F10", Action::BetaSetUpscaler(""), b.upscaler.is_empty()),
        ("DLSS", Action::BetaSetUpscaler("dlss"), b.upscaler == "dlss"),
        ("FSR", Action::BetaSetUpscaler("fsr"), b.upscaler == "fsr"),
        ("DittoSR", Action::BetaSetUpscaler("dittosr"), b.upscaler == "dittosr"),
        ("Off (Jogo)", Action::BetaSetUpscaler("off"), b.upscaler == "off"),
        ("Esc. Auto", Action::BetaSetScale(""), b.upscaler_scale.is_empty()),
        ("Quality", Action::BetaSetScale("quality"), b.upscaler_scale == "quality"),
        ("Balanced", Action::BetaSetScale("balanced"), b.upscaler_scale == "balanced"),
        ("Perf.", Action::BetaSetScale("performance"), b.upscaler_scale == "performance"),
    ];
    let fg_row = [
        ("FG: Menu F10", Action::BetaSetFrameGen(""), b.framegen.is_empty()),
        ("Off", Action::BetaSetFrameGen("off"), b.framegen == "off"),
        ("2x", Action::BetaSetFrameGen("2x"), b.framegen == "2x"),
        ("3x", Action::BetaSetFrameGen("3x"), b.framegen == "3x"),
        ("4x", Action::BetaSetFrameGen("4x"), b.framegen == "4x"),
        ("Ger. Auto", Action::BetaSetGenerator(""), b.frame_generator.is_empty()),
        ("DLSS-G", Action::BetaSetGenerator("dlss"), b.frame_generator == "dlss"),
        ("FSR-G", Action::BetaSetGenerator("fsr"), b.frame_generator == "fsr"),
        ("MVFG", Action::BetaSetGenerator("mvfg"), b.frame_generator == "mvfg"),
    ];
    let ctrl_row = [
        ("Input: Padrão", Action::BetaSetControls(""), b.controls.is_empty()),
        ("Teclado+Mouse", Action::BetaSetControls("mnk"), b.controls == "mnk"),
        ("Controle", Action::BetaSetControls("pad"), b.controls == "pad"),
        ("Íc. Auto", Action::BetaSetPrompts("auto"), b.prompts == "auto" || b.prompts.is_empty()),
        ("PS5", Action::BetaSetPrompts("playstation"), b.prompts == "playstation"),
        ("Teclas", Action::BetaSetPrompts("keys"), b.prompts == "keys"),
        ("MFG Unlocker", Action::BetaToggleMfg, b.mfg_unlocker),
        ("Ir p/ Menu (-skipToIIS)", Action::BetaToggleSkipIntro, b.skip_intro),
        ("Overlay F9", Action::BetaTogglePerfOverlay, b.perf_overlay),
    ];
    let perf_row = [
        ("Wait: Padrão (Orig.)", Action::BetaSetPipelineWait(""), b.pipeline_wait_ms.is_empty() || b.pipeline_wait_ms == "0"),
        ("8 ms (Opt.)", Action::BetaSetPipelineWait("8"), b.pipeline_wait_ms == "8"),
        ("16 ms", Action::BetaSetPipelineWait("16"), b.pipeline_wait_ms == "16"),
        ("Tex: Padrão", Action::BetaSetTextureDetail(""), b.texture_detail.is_empty()),
        ("Tex -1 (8GB)", Action::BetaSetTextureDetail("1 level down"), b.texture_detail == "1 level down"),
        ("Tex -2 (6GB)", Action::BetaSetTextureDetail("2 levels down"), b.texture_detail == "2 levels down"),
        ("Preload Auto", Action::BetaSetPreloadThreads(""), b.preload_threads.is_empty()),
        ("Threads Méd.", Action::BetaSetPreloadThreads("medium"), b.preload_threads == "medium"),
        ("Threads Baix.", Action::BetaSetPreloadThreads("low"), b.preload_threads == "low"),
    ];

    let inner_w = full_w - s(28);
    let row_slices: [&[(&str, Action, bool)]; 7] = [
        &console_row,
        &fps_disp_row,
        &res_row,
        &up_row,
        &fg_row,
        &ctrl_row,
        &perf_row,
    ];
    let cfg_h = measure_chips_rows(inner_w, &row_slices, dpi);
    fill_round_card(
        dc,
        RECT { left: pad_l, top: y, right: pad_l + full_w, bottom: y + cfg_h },
        scale(12, dpi),
        colors::CARD,
        colors::BORDER,
        1,
    );
    draw_text(
        dc,
        "Configuração Isolada do RafxBeta (salva em %LOCALAPPDATA%\\RafxBeta\\rafxbeta-launcher.txt)",
        RECT { left: pad_l + s(14), top: y + s(10), right: pad_l + full_w - s(14), bottom: y + s(32) },
        13,
        700,
        colors::LILAC,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
        dpi,
        false,
    );
    let mut cy = y + s(40);
    let titles = [
        "Console & Stream Budget (--console + --stream-budget)",
        "Taxa de Quadros & Janela",
        "Resolução de Saída",
        "Upscaler & Escala Interna",
        "Frame Generation & Gerador",
        "Controles, Ícones & Utilitários Beta",
        "Anti-Stutter PSO (PIPELINE_WAIT_MS), Texturas VRAM & Threads de Preload",
    ];
    for (title, row) in titles.into_iter().zip(row_slices) {
        cy = draw_chips_row(dc, st, [pad_l + s(14), cy, inner_w], title, row, dpi);
    }
    y += cfg_h + s(10);

    // 4. Isolated SDK Downloads & Folder Card (%LOCALAPPDATA%\RafxBeta)
    let gap = s(10);
    let half_w = (full_w - gap) / 2;
    let sdk_cards = [
        (
            "Agility SDK 1.620.2 (Beta)",
            "Obrigatório no RafxBeta (D3D12SDKVersion 620) em bin\\D3D12.",
            st.beta_status.d3d12_installed,
            "d3d12",
            "Beta D3D12 1.620.2",
        ),
        (
            "NVIDIA DLSS SDK (Beta)",
            "Isolado em %LOCALAPPDATA%\\RafxBeta\\nvidia-sdk.",
            st.beta_status.dlss_installed,
            "dlss",
            "Beta DLSS SDK",
        ),
        (
            "AMD FidelityFX FSR (Beta)",
            "Requer loader, upscaler e framegen em %LOCALAPPDATA%\\RafxBeta\\fsr.",
            st.beta_status.fsr_installed,
            "fsr",
            "Beta AMD FSR SDK",
        ),
        (
            "MFG Unlocker (Beta)",
            "Isolado em %LOCALAPPDATA%\\RafxBeta\\mfg (RTX 20/30).",
            st.beta_status.mfg_installed,
            "mfg",
            "Beta MFG Unlocker",
        ),
    ];
    for (i, (title, desc, installed, kind, label)) in sdk_cards.into_iter().enumerate() {
        let cx = pad_l + (i as i32 % 2) * (half_w + gap);
        let c_y = y + (i as i32 / 2) * s(96);
        fill_round_card(
            dc,
            RECT { left: cx, top: c_y, right: cx + half_w, bottom: c_y + s(86) },
            scale(10, dpi),
            colors::CARD,
            colors::BORDER,
            1,
        );
        draw_text(
            dc,
            title,
            RECT { left: cx + s(12), top: c_y + s(8), right: cx + half_w - s(112), bottom: c_y + s(28) },
            13,
            700,
            colors::TEXT,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
            dpi,
            false,
        );
        draw_text(
            dc,
            if installed { "Instalado ✓" } else { "Não instalado" },
            RECT { left: cx + half_w - s(110), top: c_y + s(8), right: cx + half_w - s(12), bottom: c_y + s(28) },
            11,
            600,
            if installed { colors::MINT } else { colors::AMBER },
            DT_RIGHT | DT_VCENTER | DT_SINGLELINE,
            dpi,
            false,
        );
        draw_text(
            dc,
            desc,
            RECT { left: cx + s(12), top: c_y + s(28), right: cx + half_w - s(12), bottom: c_y + s(46) },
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
            "Reinstalar na Pasta Beta"
        } else {
            "Baixar para RafxBeta"
        };
        draw_button(
            dc,
            st,
            RECT { left: cx + s(12), top: c_y + s(50), right: cx + s(212), bottom: c_y + s(78) },
            btn_lbl,
            Action::BetaDownloadSdk { label, kind },
            btn_style(false, !installed),
            dpi,
        );
    }
    y += s(194);

    // 5. Maintenance, Preload & Logs Actions Card
    let maint_h = s(96);
    fill_round_card(
        dc,
        RECT { left: pad_l, top: y, right: pad_l + full_w, bottom: y + maint_h },
        scale(10, dpi),
        colors::CARD_ALT,
        colors::BORDER,
        1,
    );
    let m_pad = s(12);
    let m_gap = s(10);
    let col4_w = (full_w - m_pad * 2 - m_gap * 3) / 4;
    let r1_top = y + s(10);
    let r1_bot = y + s(44);
    let r2_top = y + s(52);
    let r2_bot = y + s(86);
    let col2_w = (full_w - m_pad * 2 - m_gap) / 2;

    draw_button(
        dc,
        st,
        RECT { left: pad_l + m_pad, top: r1_top, right: pad_l + m_pad + col4_w, bottom: r1_bot },
        if st.download_busy.as_deref() == Some("Beta Pré-compilação (Preload)") {
            "Pré-compilando..."
        } else {
            "Pré-compilar Beta (Preload)"
        },
        Action::BetaPreload,
        BtnStyle::Active,
        dpi,
    );
    draw_button(
        dc,
        st,
        RECT { left: pad_l + m_pad + col4_w + m_gap, top: r1_top, right: pad_l + m_pad + col4_w * 2 + m_gap, bottom: r1_bot },
        "Abrir Logs (.log)",
        Action::BetaOpenLogs,
        BtnStyle::Normal,
        dpi,
    );
    draw_button(
        dc,
        st,
        RECT { left: pad_l + m_pad + (col4_w + m_gap) * 2, top: r1_top, right: pad_l + m_pad + col4_w * 3 + m_gap * 2, bottom: r1_bot },
        "Zip Logs (Beta)",
        Action::BetaZipLogs,
        BtnStyle::Normal,
        dpi,
    );
    draw_button(
        dc,
        st,
        RECT { left: pad_l + m_pad + (col4_w + m_gap) * 3, top: r1_top, right: pad_l + full_w - m_pad, bottom: r1_bot },
        "Limpar Cache Beta",
        Action::BetaClearCache,
        BtnStyle::Normal,
        dpi,
    );
    draw_button(
        dc,
        st,
        RECT { left: pad_l + m_pad, top: r2_top, right: pad_l + m_pad + col2_w, bottom: r2_bot },
        "Abrir Pasta %LOCALAPPDATA%\\RafxBeta",
        Action::BetaOpenFolder,
        BtnStyle::Normal,
        dpi,
    );
    draw_button(
        dc,
        st,
        RECT { left: pad_l + m_pad + col2_w + m_gap, top: r2_top, right: pad_l + full_w - m_pad, bottom: r2_bot },
        "Atualizar Status & NVAPI",
        Action::RefreshStatus,
        BtnStyle::Normal,
        dpi,
    );
    y += maint_h + s(12);

    // 6. Log Panel
    let log_h = ((body_bot - y - s(10)).max(s(190))).min(s(320));
    paint_log_card(
        dc,
        st,
        RECT { left: pad_l, top: y, right: pad_l + full_w, bottom: y + log_h },
        "Console & Logs do RafxBeta (Instável) — Use roda do mouse ou barra à direita",
        colors::AMBER,
        dpi,
    );

    let content_end = (y + log_h + st.scroll_y) - body_top + s(12);
    st.max_scroll = (content_end - (body_bot - body_top)).max(0);
}
