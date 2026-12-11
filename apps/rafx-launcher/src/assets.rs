//! Everything the launcher carries inside itself: the Kuromi frames, the
//! fonts and the window icon.

/// The nine frames of the Kuromi stare animation, 512 px tall.
pub const KUROMI_FRAMES: [&[u8]; 9] = [
    include_bytes!("../assets/kuromi/frame01_512.png"),
    include_bytes!("../assets/kuromi/frame02_512.png"),
    include_bytes!("../assets/kuromi/frame03_512.png"),
    include_bytes!("../assets/kuromi/frame04_512.png"),
    include_bytes!("../assets/kuromi/frame05_512.png"),
    include_bytes!("../assets/kuromi/frame06_512.png"),
    include_bytes!("../assets/kuromi/frame07_512.png"),
    include_bytes!("../assets/kuromi/frame08_512.png"),
    include_bytes!("../assets/kuromi/frame09_512.png"),
];

/// The square Kuromi icon.
pub const ICON: &[u8] = include_bytes!("../assets/kuromi/kuromi_256.png");

pub const QUICKSAND: &[u8] = include_bytes!("../assets/fonts/Quicksand.ttf");
pub const CHERRY_BOMB: &[u8] = include_bytes!("../assets/fonts/CherryBombOne-Regular.ttf");
