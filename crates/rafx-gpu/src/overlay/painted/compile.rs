//! The compiling panel, painted: Kuromi, the count of pipelines and the bar
//! under her.

use std::sync::Arc;

use super::canvas::{Align, Canvas};
use super::kuromi;
use crate::overlay::Painter;

/// The panel's size in reference units.
const W: f32 = 300.0;
const H: f32 = 208.0;

/// The colours, as the launcher's: deep purple, lavender text, pink values.
const GROUND: [u8; 3] = [26, 17, 38];
const BORDER: [u8; 3] = [61, 43, 88];
const PINK: [u8; 3] = [244, 163, 200];
const LAVENDER: [u8; 3] = [195, 171, 236];
const TEXT: [u8; 3] = [245, 239, 251];
const DIM: [u8; 3] = [165, 147, 188];

/// Reference units to pixels for a screen `height` high (as the small panel).
fn scale(height: u32) -> f32 {
    (height as f32 / 941.0).max(0.5)
}

/// The picture of the compiling panel: `made` of `of` pipelines, with
/// Kuromi's `frame`.
pub fn painter(made: u64, of: u64, loading_cache: bool, frame: usize) -> Painter {
    Arc::new(move |width, height| {
        let k = scale(height);
        let w = (W * k).round() as u32;
        let h = (H * k).round() as u32;
        if w < 120 || h < 90 || w > width || h > height {
            return None;
        }
        let mut c = Canvas::new(w, h);
        c.k = k;
        let (wf, hf) = (w as f32, h as f32);
        let radius = 14.0 * k;
        // The panel: a lavender line around the dark ground.
        c.rounded_rect(0.0, 0.0, wf, hf, radius, BORDER, 0.96);
        c.rounded_rect(1.0, 1.0, wf - 2.0, hf - 2.0, radius - 1.0, GROUND, 0.94);

        // Kuromi, centred, her animation frame, over a soft glow.
        let kh = 104.0 * k;
        let kw = kh * kuromi::W as f32 / kuromi::H as f32;
        let glow = 58.0 * k;
        c.rounded_rect(
            wf / 2.0 - glow,
            6.0 * k + kh / 2.0 - glow,
            glow * 2.0,
            glow * 2.0,
            glow,
            PINK,
            0.10,
        );
        c.image(
            (wf - kw) / 2.0,
            6.0 * k,
            kw,
            kh,
            kuromi::FRAMES[frame % kuromi::FRAMES.len()],
            kuromi::W,
            kuromi::H,
            1.0,
        );

        // The title on the left and the count on the right.
        let title = if loading_cache { "Carregando shaders" } else { "Compilando shaders" };
        c.text(18.0 * k, 118.0 * k, 15.0 * k, 700, PINK, 1.0, Align::Left, title);
        let count = format!("{made} / {of}");
        c.text(wf - 18.0 * k, 120.0 * k, 13.0 * k, 600, TEXT, 1.0, Align::Right, &count);

        // The bar.
        let fraction = if of == 0 { 0.0 } else { (made as f64 / of as f64).clamp(0.0, 1.0) as f32 };
        let (bx, by, bw, bh) = (18.0 * k, 148.0 * k, wf - 36.0 * k, 12.0 * k);
        c.rounded_rect(bx, by, bw, bh, bh / 2.0, BORDER, 1.0);
        if fraction > 0.0 {
            let fill_w = (bw * fraction).max(bh);
            let steps = 40;
            for i in 0..steps {
                let t0 = i as f32 / steps as f32;
                let t1 = (i + 1) as f32 / steps as f32;
                if t0 >= fraction {
                    break;
                }
                let color = mix(PINK, LAVENDER, t0);
                let x0 = bx + fill_w * t0;
                let x1 = bx + fill_w * (t1.min(fraction));
                c.rounded_rect(x0, by, x1 - x0 + 0.6, bh, bh / 2.0, color, 1.0);
            }
        }

        // The percent and the promise.
        c.text(18.0 * k, 168.0 * k, 12.0 * k, 600, PINK, 1.0, Align::Left, &format!("{:.0}%", fraction * 100.0));
        c.text(
            wf - 18.0 * k,
            170.0 * k,
            10.0 * k,
            400,
            DIM,
            1.0,
            Align::Right,
            "o cache fica salvo em RafxVictory",
        );

        Some((w, h, super::straight(&c.px)))
    })
}

/// Two colours mixed, `t` from 0 to 1.
fn mix(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    let t = t.clamp(0.0, 1.0);
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    [f(a[0], b[0]), f(a[1], b[1]), f(a[2], b[2])]
}

#[cfg(test)]
mod tests {
    use super::painter;

    /// The panel at a 1080p output: it fits, it is proportioned, and its
    /// picture is left in the temporary folder for a look.
    #[test]
    fn the_panel_fits_a_1080p_output() {
        let paint = painter(1234, 5000, false, 2);
        let (w, h, px) = paint(1920, 1080).expect("a panel for a 1080p output");
        assert!(w > 200 && h > 100, "{w}x{h}");
        assert_eq!(px.len(), (w * h) as usize);
        let mut raw = Vec::with_capacity(px.len() * 4);
        for p in &px {
            raw.extend_from_slice(p);
        }
        let path = std::env::temp_dir().join(format!("rafx-compile-panel-{w}x{h}.rgba"));
        std::fs::write(&path, raw).expect("the temporary folder");
        println!("panel written to {}", path.display());
    }

    #[test]
    fn a_panel_too_wide_for_the_output_is_not_drawn() {
        assert!(painter(1, 2, false, 0)(200, 120).is_none());
    }
}
