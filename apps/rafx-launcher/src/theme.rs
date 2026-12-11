//! The launcher's face: the palette, the fonts and the little hand-drawn
//! widgets every screen is built from.

use eframe::egui::{
    self, Align, Color32, CornerRadius, FontFamily, FontId, Margin, Pos2, Rect, Response,
    RichText, Sense, Stroke, Ui, pos2, vec2,
};

use crate::assets;

// --- The palette ---------------------------------------------------------

pub const VOID: Color32 = Color32::from_rgb(0x0d, 0x08, 0x15);
pub const BG_TOP: Color32 = Color32::from_rgb(0x1a, 0x11, 0x27);
pub const BG_BOTTOM: Color32 = Color32::from_rgb(0x0e, 0x09, 0x16);
pub const CARD: Color32 = Color32::from_rgb(0x21, 0x17, 0x32);
pub const CARD_TOP: Color32 = Color32::from_rgb(0x2a, 0x1d, 0x40);
pub const BORDER: Color32 = Color32::from_rgb(0x3a, 0x29, 0x53);
pub const BORDER_SOFT: Color32 = Color32::from_rgb(0x2e, 0x21, 0x44);

pub const PINK: Color32 = Color32::from_rgb(0xf4, 0xa3, 0xc8);
pub const PINK_DEEP: Color32 = Color32::from_rgb(0xd9, 0x6f, 0xa6);
pub const LAVENDER: Color32 = Color32::from_rgb(0xc3, 0xab, 0xec);
pub const PURPLE: Color32 = Color32::from_rgb(0x82, 0x60, 0xbf);
pub const PURPLE_DEEP: Color32 = Color32::from_rgb(0x5a, 0x3f, 0x8c);
pub const TEXT: Color32 = Color32::from_rgb(0xf5, 0xef, 0xfb);
pub const MUTED: Color32 = Color32::from_rgb(0xa5, 0x93, 0xbc);
pub const FAINT: Color32 = Color32::from_rgb(0x6f, 0x60, 0x87);
pub const MINT: Color32 = Color32::from_rgb(0x93, 0xe6, 0xc2);
pub const GOLD: Color32 = Color32::from_rgb(0xf3, 0xc8, 0x74);
pub const ROSE: Color32 = Color32::from_rgb(0xf4, 0x82, 0x9c);

pub const RADIUS: CornerRadius = CornerRadius::same(16);

// --- Fonts ---------------------------------------------------------------

pub fn display(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("display".into()))
}

pub fn body(size: f32) -> FontId {
    FontId::proportional(size)
}

pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "quicksand".to_owned(),
        std::sync::Arc::new(egui::FontData::from_static(assets::QUICKSAND)),
    );
    fonts.font_data.insert(
        "cherry".to_owned(),
        std::sync::Arc::new(egui::FontData::from_static(assets::CHERRY_BOMB)),
    );
    fonts
        .families
        .get_mut(&FontFamily::Proportional)
        .expect("the default proportional family")
        .insert(0, "quicksand".to_owned());
    fonts
        .families
        .insert(FontFamily::Name("display".into()), vec!["cherry".to_owned()]);
    ctx.set_fonts(fonts);
}

pub fn apply_style(ctx: &egui::Context) {
    ctx.set_theme(egui::ThemePreference::Dark);
    ctx.all_styles_mut(|style| {
    style.visuals = egui::Visuals::dark();
    let v = &mut style.visuals;
    v.panel_fill = Color32::TRANSPARENT;
    v.window_fill = CARD;
    v.extreme_bg_color = VOID;
    v.faint_bg_color = CARD_TOP;
    v.override_text_color = Some(TEXT);
    v.widgets.noninteractive.bg_fill = CARD;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER_SOFT);
    v.widgets.inactive.bg_fill = CARD_TOP;
    v.widgets.inactive.weak_bg_fill = CARD_TOP;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER);
    v.widgets.hovered.bg_fill = PURPLE_DEEP;
    v.widgets.hovered.weak_bg_fill = PURPLE_DEEP;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, PINK_DEEP);
    v.widgets.active.bg_fill = PURPLE;
    v.widgets.active.weak_bg_fill = PURPLE;
    v.widgets.active.bg_stroke = Stroke::new(1.0, PINK);
    v.selection.bg_fill = PURPLE_DEEP;
    v.selection.stroke = Stroke::new(1.0, PINK);
    v.hyperlink_color = PINK;
    v.window_corner_radius = CornerRadius::same(18);
    style.spacing.item_spacing = vec2(10.0, 10.0);
    style.spacing.button_padding = vec2(14.0, 8.0);
    });
}

// --- Painting helpers ----------------------------------------------------

/// Mixes two colours (`t` from 0 to 1).
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(
        f(a.r(), b.r()),
        f(a.g(), b.g()),
        f(a.b(), b.b()),
        f(a.a(), b.a()),
    )
}

pub fn alpha(color: Color32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), a)
}

/// The vertical gradient every screen sits on, with a slow drift of
/// sparkles over it.
pub fn paint_backdrop(ui: &Ui) {
    let rect = ui.ctx().content_rect();
    let painter = ui.ctx().layer_painter(egui::LayerId::background());
    let strips = 64;
    for i in 0..strips {
        let t = i as f32 / (strips - 1) as f32;
        let y = rect.top() + rect.height() * t;
        let color = mix(BG_TOP, BG_BOTTOM, t);
        painter.rect_filled(
            Rect::from_min_max(pos2(rect.left(), y), pos2(rect.right(), y + rect.height() / strips as f32 + 1.0)),
            0.0,
            color,
        );
    }
    // A soft purple glow in the top right corner, behind the Kuromi.
    let glow = Rect::from_min_max(
        pos2(rect.right() - 420.0, rect.top() - 120.0),
        pos2(rect.right() + 80.0, rect.top() + 340.0),
    );
    painter.circle_filled(glow.center(), 280.0, alpha(PURPLE_DEEP, 26));
    painter.circle_filled(glow.center(), 180.0, alpha(PURPLE, 18));

    let time = ui.ctx().input(|i| i.time) as f32;
    let mut seed = 0x9e37_79b9_u32;
    let mut rand = || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed as f32 / u32::MAX as f32
    };
    for i in 0..26 {
        let x = rect.left() + rand() * rect.width();
        let y = rect.top() + rand() * rect.height();
        let phase = time * 0.8 + i as f32 * 1.7;
        let twinkle = 0.25 + 0.35 * (phase.sin() * 0.5 + 0.5);
        let r = 1.2 + rand() * 1.6;
        let color = alpha(if i % 3 == 0 { PINK } else { LAVENDER }, (twinkle * 255.0) as u8);
        star(&painter, pos2(x, y), r * 2.6, color);
    }
}

/// A four-pointed sparkle.
pub fn star(painter: &egui::Painter, center: Pos2, r: f32, color: Color32) {
    let w = r * 0.28;
    painter.add(egui::Shape::convex_polygon(
        vec![
            center + vec2(0.0, -r),
            center + vec2(w, -w),
            center + vec2(r, 0.0),
            center + vec2(w, w),
            center + vec2(0.0, r),
            center + vec2(-w, w),
            center + vec2(-r, 0.0),
            center + vec2(-w, -w),
        ],
        color,
        Stroke::NONE,
    ));
}


pub fn paint_image(ui: &Ui, rect: Rect, texture: &egui::TextureHandle) {
    let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    ui.painter().image(texture.id(), rect, uv, Color32::WHITE);
}

// --- Widgets -------------------------------------------------------------

/// The rounded card every block sits in.
pub fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::new()
        .fill(CARD)
        .stroke(Stroke::new(1.0, BORDER_SOFT))
        .corner_radius(RADIUS)
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

pub fn section(ui: &mut Ui, title: &str) {
    ui.label(
        RichText::new(title.to_uppercase()).size(11.0).color(MUTED),
    );
    ui.add_space(2.0);
}

/// A small rounded tag, like `Series X` or `admin`.
pub fn chip(ui: &mut Ui, text: &str, color: Color32) -> Response {
    let font = body(11.5);
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font.clone(), color);
    let size = galley.size() + vec2(16.0, 7.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(9), alpha(color, 26));
    painter.rect_stroke(
        rect,
        CornerRadius::same(9),
        Stroke::new(1.0, alpha(color, 90)),
        egui::StrokeKind::Inside,
    );
    painter.galley(rect.min + vec2(8.0, 3.5), galley, color);
    response
}

/// A pill button painted by hand: filled with the accent when primary.
pub fn pill(ui: &mut Ui, label: &str, primary: bool) -> Response {
    pill_state(ui, label, primary, None, true)
}

pub fn pill_sized(ui: &mut Ui, label: &str, primary: bool, min_width: Option<f32>) -> Response {
    pill_state(ui, label, primary, min_width, true)
}

/// [`pill`] that can also be drawn disabled (still laid out, not clicked).
pub fn pill_state(ui: &mut Ui, label: &str, primary: bool, min_width: Option<f32>, enabled: bool) -> Response {
    let font = body(13.5);
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font.clone(), TEXT);
    let mut size = galley.size() + vec2(34.0, 16.0);
    if let Some(w) = min_width {
        size.x = size.x.max(w);
    }
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    let hovered = enabled && response.hovered();
    let (fill, text_color, border) = if !enabled {
        (alpha(CARD_TOP, 120), FAINT, alpha(BORDER, 120))
    } else if primary {
        let fill = if hovered { mix(PINK, Color32::WHITE, 0.18) } else { PINK };
        (fill, VOID, alpha(PINK, 0))
    } else {
        let fill = if hovered { CARD_TOP } else { alpha(CARD_TOP, 200) };
        (fill, TEXT, BORDER)
    };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(11), fill);
    if border.a() > 0 {
        painter.rect_stroke(rect, CornerRadius::same(11), Stroke::new(1.0, border), egui::StrokeKind::Inside);
    }
    painter.galley(rect.center() - galley.size() / 2.0, galley, text_color);
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response
}

/// One choice of a segmented control.
pub fn segment(ui: &mut Ui, label: &str, selected: bool, width: f32) -> Response {    let font = body(12.5);
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font, if selected { VOID } else { MUTED });
    let size = vec2(width, 30.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let painter = ui.painter();
    if selected {
        painter.rect_filled(rect, CornerRadius::same(8), PINK);
    } else if response.hovered() {
        painter.rect_filled(rect, CornerRadius::same(8), alpha(PURPLE_DEEP, 70));
    }
    painter.galley(
        rect.center() - galley.size() / 2.0,
        galley,
        if selected { VOID } else { MUTED },
    );
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response
}

/// A labeled row: caption on the left, value on the right.
pub fn info_row(ui: &mut Ui, caption: &str, value: &str) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(caption).size(12.0).color(MUTED));
        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
            ui.label(RichText::new(value).size(12.0).color(TEXT));
        });
    });
}

/// A cute switch: a rounded track with a knob, pink when on.
pub fn toggle(ui: &mut Ui, label: &str, on: &mut bool) -> Response {
    let font = body(12.5);
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font, TEXT);
    let size = vec2(galley.size().x + 58.0, 26.0);
    let (rect, mut response) = ui.allocate_exact_size(size, Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    let switch = Rect::from_min_size(pos2(rect.right() - 40.0, rect.center().y - 9.0), vec2(40.0, 18.0));
    let painter = ui.painter();
    painter.galley(pos2(rect.left(), rect.center().y - galley.size().y / 2.0), galley, TEXT);
    painter.rect_filled(switch, CornerRadius::same(9), if *on { PINK } else { BORDER });
    let knob_x = if *on { switch.right() - 9.0 } else { switch.left() + 9.0 };
    painter.circle_filled(pos2(knob_x, switch.center().y), 6.5, if *on { VOID } else { MUTED });
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response
}

/// The animated progress bar: a rounded track with a pink-to-lavender fill.
pub fn progress_bar(ui: &mut Ui, fraction: f32, height: f32) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same((height / 2.0) as u8), alpha(BORDER, 160));
    let fraction = fraction.clamp(0.0, 1.0);
    if fraction > 0.0 {
        let fill = Rect::from_min_size(rect.min, vec2(rect.width() * fraction, rect.height()));
        let steps = 32;
        for i in 0..steps {
            let t = i as f32 / (steps - 1) as f32;
            let color = mix(PINK, LAVENDER, t);
            let x0 = fill.left() + fill.width() * i as f32 / steps as f32;
            let x1 = fill.left() + fill.width() * (i + 1) as f32 / steps as f32;
            painter.rect_filled(
                Rect::from_min_max(pos2(x0, fill.top()), pos2(x1 + 0.5, fill.bottom())),
                CornerRadius::same((height / 2.0) as u8),
                color,
            );
        }
        // A soft shine at the tip.
        painter.circle_filled(pos2(fill.right(), fill.center().y), height * 0.42, alpha(Color32::WHITE, 70));
    }
}

/// The title of a card with a small star before it.
pub fn card_title(ui: &mut Ui, title: &str) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
        star(ui.painter(), rect.center(), 6.0, PINK);
        ui.label(RichText::new(title).size(14.0).color(TEXT).strong());
    });
    ui.add_space(6.0);
}

/// The Kuromi in a rounded frame, filled with a soft purple wash.
pub fn kuromi_panel(ui: &mut Ui, texture: &egui::TextureHandle, height: f32) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, RADIUS, CARD_TOP);
    painter.rect_stroke(rect, RADIUS, Stroke::new(1.0, BORDER_SOFT), egui::StrokeKind::Inside);
    painter.circle_filled(rect.center(), height * 0.36, alpha(PURPLE, 26));
    let size = texture.resolution_vec2();
    let scale = (height * 0.86) / size.y;
    let target = Rect::from_center_size(rect.center(), size * scale);
    paint_image(ui, target, texture);
}

/// A small status dot and its label.
pub fn status_dot(ui: &mut Ui, color: Color32, label: &str) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
        ui.painter().circle_filled(rect.center(), 3.5, color);
        ui.label(RichText::new(label).size(12.0).color(MUTED));
    });
}

