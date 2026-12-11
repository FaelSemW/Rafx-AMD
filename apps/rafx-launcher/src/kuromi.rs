//! The Kuromi animation embedded in the launcher.

use std::time::Instant;

use eframe::egui;

use crate::assets;

const FRAME_MS: u128 = 140;

pub struct Kuromi {
    frames: Vec<egui::TextureHandle>,
    start: Instant,
}

impl Kuromi {
    pub fn new(ctx: &egui::Context) -> Self {
        let frames = assets::KUROMI_FRAMES
            .iter()
            .enumerate()
            .map(|(i, bytes)| {
                ctx.load_texture(format!("kuromi-{i}"), color_image(bytes), egui::TextureOptions::LINEAR)
            })
            .collect();
        Kuromi { frames, start: Instant::now() }
    }

        /// Frame 0 when still; the animation cycles while `animate` is on.
    pub fn texture(&self, animate: bool) -> &egui::TextureHandle {
        if !animate {
            return &self.frames[0];
        }
        let i = (self.start.elapsed().as_millis() / FRAME_MS) as usize % self.frames.len();
        &self.frames[i]
    }
}

pub fn color_image(bytes: &[u8]) -> egui::ColorImage {
    let img = image::load_from_memory(bytes).expect("the embedded art decodes").to_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw())
}

pub fn icon() -> egui::IconData {
    let img = image::load_from_memory(assets::ICON).expect("the embedded icon decodes").to_rgba8();
    egui::IconData { rgba: img.as_raw().clone(), width: img.width(), height: img.height() }
}
