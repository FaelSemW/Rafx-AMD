//! Dark Roxo Cute palette and high-DPI Win32 GDI drawing primitives for `rafx` GUI launcher.

#[cfg(windows)]
use windows_sys::Win32::Foundation::RECT;
#[cfg(windows)]
use windows_sys::Win32::Graphics::Gdi::{
    CLEARTYPE_QUALITY, CreateFontW, CreatePen, CreateRoundRectRgn, CreateSolidBrush, DeleteObject,
    DrawTextW, FillRgn, FrameRgn, HDC, PS_SOLID, RoundRect, SelectObject, SetBkMode, SetTextColor,
};

pub const fn rgb(r: u32, g: u32, b: u32) -> u32 {
    r | (g << 8) | (b << 16)
}

/// Core dark-purple-cute palette aligned with the in-game F1 menu.
pub mod colors {
    use super::rgb;

    pub const BG: u32 = rgb(18, 10, 30);
    pub const HEADER: u32 = rgb(26, 15, 45);
    pub const CARD: u32 = rgb(28, 17, 48);
    pub const CARD_ALT: u32 = rgb(36, 22, 62);
    pub const CHIP: u32 = rgb(44, 27, 75);
    pub const CHIP_HOVER: u32 = rgb(64, 39, 106);
    pub const CHIP_ACTIVE: u32 = rgb(118, 64, 196);
    pub const BORDER: u32 = rgb(94, 56, 154);
    pub const BORDER_GLOW: u32 = rgb(162, 106, 246);

    pub const PINK: u32 = rgb(255, 134, 208);
    pub const PINK_HOT: u32 = rgb(255, 166, 224);
    pub const PURPLE: u32 = rgb(176, 98, 255);
    pub const LILAC: u32 = rgb(196, 146, 255);
    pub const MINT: u32 = rgb(166, 244, 214);
    pub const AMBER: u32 = rgb(255, 202, 148);

    pub const TEXT: u32 = rgb(247, 238, 255);
    pub const LABEL: u32 = rgb(212, 194, 238);
    pub const MUTED: u32 = rgb(146, 122, 178);
    pub const INK: u32 = rgb(18, 10, 30);
    pub const TRACK: u32 = rgb(42, 24, 72);
}

#[cfg(windows)]
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(windows)]
pub fn scale(v: i32, dpi: i32) -> i32 {
    (v * dpi + 48) / 96
}

/// Applies Windows 11 dark titlebar & purple caption tint on a best-effort basis.
#[cfg(windows)]
pub fn apply_dwm_purple_frame(hwnd: windows_sys::Win32::Foundation::HWND) {
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
    type DwmSetAttr = unsafe extern "system" fn(
        windows_sys::Win32::Foundation::HWND,
        u32,
        *const std::ffi::c_void,
        u32,
    ) -> i32;

    let dll_name = wide("dwmapi.dll");
    // SAFETY: Standard system DLL load and function lookup; handles absent DWM APIs safely.
    let Ok(proc_addr) = (unsafe {
        let lib = LoadLibraryW(dll_name.as_ptr());
        if lib.is_null() {
            Err(())
        } else {
            let sym = b"DwmSetWindowAttribute\0";
            GetProcAddress(lib, sym.as_ptr()).ok_or(())
        }
    }) else {
        return;
    };
    // SAFETY: `DwmSetWindowAttribute` signature matches Windows SDK `dwmapi.h`.
    let set_attr: DwmSetAttr = unsafe { std::mem::transmute(proc_addr) };
    let dark: u32 = 1;
    let caption: u32 = colors::HEADER;
    let border: u32 = colors::BORDER;
    // SAFETY: Passing stack `u32` values matching attribute sizes (4 bytes each).
    unsafe {
        let _ = set_attr(hwnd, 20, (&raw const dark).cast(), 4);
        let _ = set_attr(hwnd, 35, (&raw const caption).cast(), 4);
        let _ = set_attr(hwnd, 34, (&raw const border).cast(), 4);
    }
}

#[cfg(windows)]
pub fn fill_rect(dc: HDC, r: RECT, color: u32) {
    // SAFETY: `dc` is valid during `WM_PAINT`; brush is deleted right after use.
    unsafe {
        let brush = CreateSolidBrush(color);
        windows_sys::Win32::Graphics::Gdi::FillRect(dc, &r, brush);
        DeleteObject(brush);
    }
}

#[cfg(windows)]
pub fn fill_round_card(dc: HDC, r: RECT, radius: i32, bg: u32, border: u32, thickness: i32) {
    // SAFETY: Valid GDI DC and properly balanced GDI handles deleted before return.
    unsafe {
        let rgn = CreateRoundRectRgn(r.left, r.top, r.right + 1, r.bottom + 1, radius, radius);
        let fill_b = CreateSolidBrush(bg);
        FillRgn(dc, rgn, fill_b);
        if thickness > 0 {
            let stroke_b = CreateSolidBrush(border);
            FrameRgn(dc, rgn, stroke_b, thickness, thickness);
            DeleteObject(stroke_b);
        }
        DeleteObject(fill_b);
        DeleteObject(rgn);
    }
}

#[cfg(windows)]
pub fn draw_gradient_bar(dc: HDC, left: i32, top: i32, width: i32, height: i32) {
    if width <= 0 || height <= 0 {
        return;
    }
    let steps = (width / 4).clamp(16, 120);
    let mix = |a: u32, b: u32, t: f32| -> u32 {
        let r0 = (a & 0xFF) as f32;
        let g0 = ((a >> 8) & 0xFF) as f32;
        let b0 = ((a >> 16) & 0xFF) as f32;
        let r1 = (b & 0xFF) as f32;
        let g1 = ((b >> 8) & 0xFF) as f32;
        let b1 = ((b >> 16) & 0xFF) as f32;
        rgb(
            (r0 + (r1 - r0) * t).round() as u32,
            (g0 + (g1 - g0) * t).round() as u32,
            (b0 + (b1 - b0) * t).round() as u32,
        )
    };
    for i in 0..steps {
        let x0 = left + (width * i) / steps;
        let x1 = left + (width * (i + 1)) / steps;
        let t = i as f32 / (steps - 1).max(1) as f32;
        let col = if t < 0.5 {
            mix(colors::PINK, colors::PURPLE, t * 2.0)
        } else {
            mix(colors::PURPLE, colors::LILAC, (t - 0.5) * 2.0)
        };
        fill_rect(dc, RECT { left: x0, top, right: x1, bottom: top + height }, col);
    }
}

#[cfg(windows)]
pub fn draw_progress_bar(dc: HDC, r: RECT, pct: f32, dpi: i32) {
    let rad = scale(10, dpi);
    fill_round_card(dc, r, rad, colors::TRACK, colors::BORDER, 1);
    let clamped = pct.clamp(0.0, 100.0);
    if clamped <= 0.05 {
        return;
    }
    let pad = 2;
    let inner_w = (r.right - r.left - pad * 2).max(0);
    let fill_w = ((f32::from(inner_w as u16)) * (clamped / 100.0)).round() as i32;
    if fill_w <= 2 {
        return;
    }
    let inner = RECT {
        left: r.left + pad,
        top: r.top + pad,
        right: (r.left + pad + fill_w).min(r.right - pad),
        bottom: r.bottom - pad,
    };
    // SAFETY: Pen/Brush selected and restored cleanly before deletion.
    unsafe {
        let pen = CreatePen(PS_SOLID, 0, colors::PURPLE);
        let brush = CreateSolidBrush(colors::PURPLE);
        let old_p = SelectObject(dc, pen);
        let old_b = SelectObject(dc, brush);
        RoundRect(dc, inner.left, inner.top, inner.right, inner.bottom, rad - 2, rad - 2);
        SelectObject(dc, old_p);
        SelectObject(dc, old_b);
        DeleteObject(pen);
        DeleteObject(brush);
    }
    let sheen_h = ((inner.bottom - inner.top) / 3).max(2);
    fill_rect(
        dc,
        RECT {
            left: inner.left + 4,
            top: inner.top + 1,
            right: (inner.right - 4).max(inner.left + 4),
            bottom: inner.top + sheen_h,
        },
        colors::PINK,
    );
}

#[cfg(windows)]
pub fn draw_cute_heart(dc: HDC, x: i32, y: i32, unit: i32) {
    const MASK: [&str; 6] = [
        ".XX.XX.",
        "XXXXXXX",
        "XXXXXXX",
        ".XXXXX.",
        "..XXX..",
        "...X...",
    ];
    let u = unit.max(2);
    for (row, line) in MASK.iter().enumerate() {
        for (col, ch) in line.bytes().enumerate() {
            if ch == b'X' {
                let px = x + col as i32 * u;
                let py = y + row as i32 * u;
                fill_rect(
                    dc,
                    RECT { left: px, top: py, right: px + u, bottom: py + u },
                    colors::PINK,
                );
            }
        }
    }
    fill_rect(
        dc,
        RECT { left: x + 8 * u, top: y + u, right: x + 9 * u, bottom: y + 2 * u },
        colors::LILAC,
    );
    fill_rect(
        dc,
        RECT { left: x + 9 * u, top: y, right: x + 10 * u, bottom: y + u },
        colors::MINT,
    );
}

#[cfg(windows)]
pub fn draw_app_icon(dc: HDC, x: i32, y: i32, size: i32) {
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{DI_NORMAL, DrawIconEx, IMAGE_ICON, LR_SHARED, LoadImageW};
    let sz = size.max(16);
    // SAFETY: Loads the shared icon resource #1 embedded in rafx.exe and paints it cleanly onto `dc`.
    unsafe {
        let inst = GetModuleHandleW(std::ptr::null());
        let icon = LoadImageW(inst, std::ptr::without_provenance(1), IMAGE_ICON, sz, sz, LR_SHARED);
        if !icon.is_null() {
            let _ = DrawIconEx(dc, x, y, icon, sz, sz, 0, std::ptr::null_mut(), DI_NORMAL);
        } else {
            draw_cute_heart(dc, x, y + sz / 4, (sz / 10).max(2));
        }
    }
}

/// Draws a sleek purple-pink vertical scrollbar inside `track`, returning the clickable thumb `RECT`.
#[cfg(windows)]
pub fn draw_scrollbar(
    dc: HDC,
    track: RECT,
    offset: i32,
    max_offset: i32,
    visible_span: i32,
    dpi: i32,
) -> Option<RECT> {
    if max_offset <= 0 || track.bottom - track.top < scale(24, dpi) {
        return None;
    }
    let track_h = track.bottom - track.top;
    let total = (max_offset + visible_span.max(1)).max(1);
    let thumb_h = ((track_h as i64 * visible_span.max(1) as i64) / total as i64)
        .clamp(scale(26, dpi) as i64, track_h as i64) as i32;
    let travel = (track_h - thumb_h).max(1);
    let clamped = offset.clamp(0, max_offset);
    let thumb_y = track.top + ((travel as i64 * clamped as i64) / max_offset as i64) as i32;
    let thumb = RECT {
        left: track.left + 1,
        top: thumb_y,
        right: track.right - 1,
        bottom: (thumb_y + thumb_h).min(track.bottom),
    };
    let rad = scale(6, dpi);
    fill_round_card(dc, track, rad, colors::TRACK, colors::BORDER, 1);
    fill_round_card(dc, thumb, rad, colors::PURPLE, colors::PINK_HOT, 1);
    Some(thumb)
}

#[cfg(windows)]
#[allow(clippy::too_many_arguments)]
pub fn draw_text(
    dc: HDC,
    text: &str,
    r: RECT,
    size_px: i32,
    weight: i32,
    color: u32,
    format: u32,
    dpi: i32,
    mono: bool,
) {
    let face = wide(if mono { "Consolas" } else { "Segoe UI" });
    let wtext = wide(text);
    // SAFETY: Creates temporary GDI font, draws text cleanly inside `dc`, and restores old font.
    unsafe {
        let font = CreateFontW(
            -scale(size_px, dpi),
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            1,
            0,
            0,
            CLEARTYPE_QUALITY as u32,
            0,
            face.as_ptr(),
        );
        let old = SelectObject(dc, font);
        SetBkMode(dc, 1);
        SetTextColor(dc, color);
        let mut rect = r;
        DrawTextW(dc, wtext.as_ptr(), -1, &mut rect, format | 0x800);
        SelectObject(dc, old);
        DeleteObject(font);
    }
}
