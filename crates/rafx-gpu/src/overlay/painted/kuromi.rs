//! The Kuromi frames the compiling panel shows, raw RGBA, 138 x 128.

pub const W: u32 = 138;
pub const H: u32 = 128;

pub const FRAMES: [&[u8]; 9] = [
    include_bytes!("kuromi/1.rgba"),
    include_bytes!("kuromi/2.rgba"),
    include_bytes!("kuromi/3.rgba"),
    include_bytes!("kuromi/4.rgba"),
    include_bytes!("kuromi/5.rgba"),
    include_bytes!("kuromi/6.rgba"),
    include_bytes!("kuromi/7.rgba"),
    include_bytes!("kuromi/8.rgba"),
    include_bytes!("kuromi/9.rgba"),
];
