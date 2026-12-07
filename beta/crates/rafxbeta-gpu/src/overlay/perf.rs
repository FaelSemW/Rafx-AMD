//! Minimalist performance HUD in the output's top left corner
//! ([`super::show_corner_painted`]): renders drop-shadowed text with a
//! transparent background using the app's velvet-purple palette.
//!
//! Toggled with F9 (`rafxbeta_hle`'s gameinput), shown from the start with
//! `RAFXBETA_PERF_OVERLAY=1`, and switched between full essentials (FPS,
//! VRAM, GPU, CPU, RAM) and compact FPS-only via `RAFXBETA_PERF_DETAILS`
//! or the live in-game menu (`set_detailed`).

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

/// Toggles of the HUD so far, odd while it shows; [`UNREAD`] until the
/// environment was read.
static TOGGLES: AtomicU32 = AtomicU32::new(UNREAD);
/// Whether extended telemetry (VRAM, GPU, CPU, RAM) renders below FPS:
/// `1` = detailed, `0` = FPS only, [`UNREAD`] until the environment was read.
static DETAILED: AtomicU32 = AtomicU32::new(UNREAD);
/// Bumped whenever [`set_detailed`] changes the HUD layout while open.
static MODE_GEN: AtomicU32 = AtomicU32::new(0);

const UNREAD: u32 = u32::MAX;

/// [`TOGGLES`], read from the environment the first time.
fn toggles() -> u32 {
    let t = TOGGLES.load(Ordering::Acquire);
    if t != UNREAD {
        return t;
    }
    let on = std::env::var("RAFXBETA_PERF_OVERLAY").is_ok_and(|v| !matches!(v.trim(), "" | "0"));
    let _ = TOGGLES.compare_exchange(UNREAD, u32::from(on), Ordering::AcqRel, Ordering::Acquire);
    TOGGLES.load(Ordering::Acquire)
}

fn parse_detailed(raw: &str) -> bool {
    !matches!(
        raw.trim().to_ascii_lowercase().as_str(),
        "0" | "off" | "false" | "fps" | "fps_only" | "compact"
    )
}

/// Whether the HUD displays VRAM, GPU, CPU, and RAM alongside FPS.
pub fn detailed() -> bool {
    let d = DETAILED.load(Ordering::Acquire);
    if d != UNREAD {
        return d != 0;
    }
    let initial = std::env::var("RAFXBETA_PERF_DETAILS").map_or(true, |v| parse_detailed(&v));
    let _ = DETAILED.compare_exchange(UNREAD, u32::from(initial), Ordering::AcqRel, Ordering::Acquire);
    DETAILED.load(Ordering::Acquire) != 0
}

/// Switches live between detailed essentials (FPS + VRAM/GPU/CPU/RAM) and
/// FPS-only mode. Takes effect immediately on the next presented frame.
pub fn set_detailed(on: bool) {
    DETAILED.store(u32::from(on), Ordering::Release);
    MODE_GEN.fetch_add(1, Ordering::AcqRel);
    if let Some(s) = sampler::lock().as_mut() {
        s.reset_refresh();
    }
}

/// Shows the HUD if it is hidden, hides it if it shows.
pub fn toggle() {
    toggles();
    // Under the sampler's lock, so that a HUD being made as it is hidden
    // is not shown after.
    let _sampler = sampler::lock();
    if TOGGLES.fetch_add(1, Ordering::AcqRel).wrapping_add(1) % 2 == 0 {
        super::hide_corner();
    }
}

/// Swap chain presents so far, on either path (the title's frames, and
/// frame generation's own with them).
static PRESENTS: AtomicU64 = AtomicU64::new(0);

/// A swap chain present was made.
pub(crate) fn presented() {
    PRESENTS.fetch_add(1, Ordering::Relaxed);
}

/// The card's busy share in percent over the last second (`NaN` before the first).
static BUSY: AtomicU32 = AtomicU32::new(u32::MAX);

/// The frame line's figures of the second just counted (`host`'s meter).
pub(crate) fn second(busy_percent: f64, _copied_mb: f64) {
    BUSY.store((busy_percent as f32).to_bits(), Ordering::Relaxed);
}

pub(crate) use sampler::frame;

mod sampler {
    use std::collections::VecDeque;
    use std::sync::{Arc, Mutex, MutexGuard};
    use std::time::{Duration, Instant};

    use super::super::{Band, Panel, Row, Span, Tone, palette};
    use super::{BUSY, MODE_GEN, Ordering, PRESENTS, TOGGLES, detailed, toggles};

    /// How often the HUD refreshes.
    const REFRESH: Duration = Duration::from_millis(250);
    /// Minimum interval between Windows CPU counter samples.
    const CPU_SAMPLE_EVERY: Duration = Duration::from_millis(500);
    /// The frames the FPS counter averages over: the last second.
    const RATE_OVER_MS: f32 = 1000.0;
    const MAX_FRAME_SAMPLES: usize = 512;
    const PRESENT_SAMPLES: usize = 5;
    /// Fixed column where metric values start in detailed mode.
    const VALUE_COL: u16 = 6;

    /// What the HUD is made from, kept while it shows.
    pub(super) struct Sampler {
        toggles: u32,
        mode_gen: u32,
        last: Instant,
        times: VecDeque<f32>,
        refreshed: Option<Instant>,
        presents: VecDeque<(Instant, u64)>,
        cpu_prev: Option<(Instant, (u64, u64))>,
        cpu_pct: Option<f32>,
    }

    impl Sampler {
        pub(super) fn reset_refresh(&mut self) {
            self.refreshed = None;
        }
    }

    static SAMPLER: Mutex<Option<Sampler>> = Mutex::new(None);

    pub(super) fn lock() -> MutexGuard<'static, Option<Sampler>> {
        SAMPLER.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Reads total system CPU `(idle, total)` counters in 100 ns units.
    fn system_cpu_times() -> Option<(u64, u64)> {
        use windows_sys::Win32::Foundation::FILETIME;
        use windows_sys::Win32::System::Threading::GetSystemTimes;
        let ft = |f: FILETIME| (u64::from(f.dwHighDateTime) << 32) | u64::from(f.dwLowDateTime);
        let z = || FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
        let (mut idle, mut kernel, mut user) = (z(), z(), z());
        // SAFETY: stack-allocated FILETIMEs with valid mutable pointers.
        let ok = unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) };
        (ok != 0).then(|| (ft(idle), ft(kernel).saturating_add(ft(user))))
    }

    /// Percentage of non-idle system CPU time between two [`system_cpu_times`] reads.
    pub(super) fn system_cpu_percent(before: (u64, u64), now: (u64, u64)) -> Option<f32> {
        let total = now.1.saturating_sub(before.1);
        if total == 0 {
            return None;
        }
        let idle = now.0.saturating_sub(before.0).min(total);
        Some(((total - idle) as f32 * 100.0 / total as f32).clamp(0.0, 100.0))
    }

    /// One of the title's frames reached the host's present.
    pub(crate) fn frame() {
        if toggles() % 2 == 0 {
            return;
        }
        let mut held = lock();
        let t = TOGGLES.load(Ordering::Acquire);
        if t % 2 == 0 {
            return;
        }
        let now = Instant::now();
        let mode_gen = MODE_GEN.load(Ordering::Acquire);
        if held.as_ref().is_none_or(|s| s.toggles != t) {
            *held = Some(Sampler {
                toggles: t,
                mode_gen,
                last: now,
                times: VecDeque::with_capacity(MAX_FRAME_SAMPLES),
                refreshed: None,
                presents: VecDeque::with_capacity(PRESENT_SAMPLES + 1),
                cpu_prev: system_cpu_times().map(|c| (now, c)),
                cpu_pct: None,
            });
        }
        let s = held.as_mut().expect("made above");
        if s.mode_gen != mode_gen {
            s.mode_gen = mode_gen;
            s.refreshed = None;
        }
        if s.refreshed.is_some() {
            let ms = now.duration_since(s.last).as_secs_f32() * 1000.0;
            s.times.push_back(ms);
            if s.times.len() > MAX_FRAME_SAMPLES {
                s.times.pop_front();
            }
        }
        s.last = now;
        if s.refreshed.is_some_and(|at| now.duration_since(at) < REFRESH) {
            return;
        }
        s.refreshed = Some(now);
        s.presents.push_back((now, PRESENTS.load(Ordering::Relaxed)));
        if s.presents.len() > PRESENT_SAMPLES {
            s.presents.pop_front();
        }
        let show_details = detailed();
        if show_details {
            let need_sample = s
                .cpu_prev
                .is_none_or(|(at, _)| now.duration_since(at) >= CPU_SAMPLE_EVERY);
            if need_sample && let Some(curr) = system_cpu_times() {
                if let Some((_, prev)) = s.cpu_prev {
                    if let Some(pct) = system_cpu_percent(prev, curr) {
                        s.cpu_pct = Some(pct);
                    }
                }
                s.cpu_prev = Some((now, curr));
            }
        }
        let panel = s.panel(show_details);
        super::super::show_corner_painted(Arc::new(move |_, h| super::super::raster_corner_text(&panel, h)));
    }

    fn span(column: u16, text: impl Into<String>, colour: [u8; 3]) -> Span {
        Span {
            column,
            text: text.into(),
            tone: Tone::Rgb(colour),
        }
    }

    fn metric_row(label: &str, label_col: [u8; 3], value: String, value_col: [u8; 3]) -> Row {
        Row {
            band: Band::Plain,
            spans: vec![span(0, label, label_col), span(VALUE_COL, value, value_col)],
        }
    }

    pub(super) fn gb(bytes: u64) -> f64 {
        bytes as f64 / f64::from(1u32 << 30)
    }

    pub(super) fn format_mem(bytes: u64) -> String {
        if bytes >= 1 << 30 {
            format!("{:.1} GB", gb(bytes))
        } else {
            format!("{} MB", bytes >> 20)
        }
    }

    fn format_short_unit(bytes: u64) -> String {
        if bytes >= 1 << 30 {
            format!("{:.1}G", gb(bytes))
        } else {
            format!("{}M", bytes >> 20)
        }
    }

    pub(super) fn format_vram(used: u64, budget: u64) -> String {
        if budget == 0 {
            return format_mem(used);
        }
        if used >= (1 << 30) && budget >= (1 << 30) {
            format!("{:.1}/{:.1} GB", gb(used), gb(budget))
        } else {
            format!("{}/{}", format_short_unit(used), format_short_unit(budget))
        }
    }

    pub(super) fn build_panel(
        fps_text: Option<(u32, Option<u32>)>,
        vram: Option<(u64, u64)>,
        gpu_busy: Option<f32>,
        cpu_pct: Option<f32>,
        ram_bytes: u64,
        show_details: bool,
    ) -> Panel {
        let mut rows = Vec::with_capacity(if show_details { 5 } else { 1 });

        let fps_col = if show_details { VALUE_COL } else { 4 };
        let mut fps_spans = vec![span(0, "FPS", palette::PINK)];
        if let Some((fps, fg_shown)) = fps_text {
            let rate = fps.to_string();
            let next_col = fps_col + rate.len() as u16 + 1;
            fps_spans.push(span(fps_col, rate, palette::TEXT));
            if let Some(shown) = fg_shown {
                fps_spans.push(span(next_col, format!("({shown})"), palette::MINT));
            }
        } else {
            fps_spans.push(span(fps_col, "--", palette::MUTED));
        }
        rows.push(Row { band: Band::Plain, spans: fps_spans });

        if show_details {
            let (vram_text, vram_colour) = match vram {
                Some((used, budget)) => {
                    let over = budget > 0 && used > budget;
                    (format_vram(used, budget), if over { palette::CORAL } else { palette::TEXT })
                }
                None => ("--".to_owned(), palette::MUTED),
            };
            rows.push(metric_row("VRAM", palette::LILAC, vram_text, vram_colour));

            let (gpu_text, gpu_colour) = match gpu_busy {
                Some(busy) if !busy.is_nan() => (
                    format!("{busy:.0}%"),
                    if busy >= 97.0 { palette::AMBER } else { palette::TEXT },
                ),
                _ => ("--%".to_owned(), palette::MUTED),
            };
            rows.push(metric_row("GPU", palette::LILAC, gpu_text, gpu_colour));

            let (cpu_text, cpu_colour) = match cpu_pct {
                Some(pct) => (format!("{pct:.0}%"), palette::TEXT),
                None => ("--%".to_owned(), palette::MUTED),
            };
            rows.push(metric_row("CPU", palette::LABEL, cpu_text, cpu_colour));

            rows.push(metric_row("RAM", palette::LABEL, format_mem(ram_bytes), palette::TEXT));
        }

        let columns = rows
            .iter()
            .flat_map(|r| &r.spans)
            .map(|sp| sp.column + rafxbeta_core::i18n::display_width(&sp.text) as u16)
            .max()
            .unwrap_or(8);

        Panel { columns, rows }
    }

    impl Sampler {
        fn panel(&self, show_details: bool) -> Panel {
            let each = crate::dlssfg::generated_each();
            let fg_shown = match (self.presents.front(), self.presents.back()) {
                (Some(&(t0, c0)), Some(&(t1, c1))) if each > 0 && t1 > t0 => {
                    Some(((c1 - c0) as f64 / t1.duration_since(t0).as_secs_f64()).round() as u32)
                }
                _ => None,
            };
            let (mut n, mut sum) = (0u32, 0.0f32);
            for &ms in self.times.iter().rev() {
                if sum >= RATE_OVER_MS {
                    break;
                }
                (n, sum) = (n + 1, sum + ms);
            }
            let fps = (n > 0 && sum > 0.0).then(|| ((n as f32 * 1000.0 / sum).round() as u32, fg_shown));
            if !show_details {
                return build_panel(fps, None, None, None, 0, false);
            }
            let vram = crate::host::host()
                .and_then(|h| h.video_memory_groups())
                .map(|g| (g[0][1], g[0][0]));
            let busy = f32::from_bits(BUSY.load(Ordering::Relaxed));
            let gpu_busy = (!busy.is_nan()).then_some(busy);
            let ram = crate::host::private_resident();
            build_panel(fps, vram, gpu_busy, self.cpu_pct, ram, true)
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn system_cpu_percent_computes_delta() {
            assert_eq!(system_cpu_percent((100, 100), (100, 100)), None);
            let pct = system_cpu_percent((1000, 2000), (1500, 3000)).unwrap();
            assert!((pct - 50.0).abs() < 0.01);
            let full = system_cpu_percent((100, 200), (100, 1200)).unwrap();
            assert!((full - 100.0).abs() < 0.01);
        }

        #[test]
        fn build_panel_switches_between_compact_and_detailed() {
            let compact = build_panel(Some((60, None)), Some((4 << 30, 8 << 30)), Some(80.0), Some(35.0), 5 << 30, false);
            assert_eq!(compact.rows.len(), 1);
            assert_eq!(compact.rows[0].spans[0].text, "FPS");
            assert_eq!(compact.rows[0].spans[1].text, "60");
            assert!(compact.columns <= 8);

            let full = build_panel(Some((60, Some(120))), Some((4 << 30, 8 << 30)), Some(80.0), Some(35.0), 5 << 30, true);
            assert_eq!(full.rows.len(), 5);
            assert_eq!(full.rows[0].spans[2].text, "(120)");
            assert_eq!(full.rows[1].spans[0].text, "VRAM");
            assert_eq!(full.rows[1].spans[1].text, "4.0/8.0 GB");
            assert_eq!(full.rows[2].spans[0].text, "GPU");
            assert_eq!(full.rows[2].spans[1].text, "80%");
            assert_eq!(full.rows[3].spans[0].text, "CPU");
            assert_eq!(full.rows[3].spans[1].text, "35%");
            assert_eq!(full.rows[4].spans[0].text, "RAM");
            assert_eq!(full.rows[4].spans[1].text, "5.0 GB");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_detailed_treats_compact_aliases_as_false() {
        assert!(!parse_detailed("0"));
        assert!(!parse_detailed("off"));
        assert!(!parse_detailed("fps"));
        assert!(!parse_detailed("fps_only"));
        assert!(parse_detailed("1"));
        assert!(parse_detailed("on"));
        assert!(parse_detailed("detailed"));
    }
}
