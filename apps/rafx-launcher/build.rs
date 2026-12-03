//! Embeds the shared `rafx.ico` icon into `rafx-launcher.exe` so Explorer and
//! the taskbar display the Rafx launcher icon without an external `.rc` tool.

fn main() {
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        icon();
    }
}

fn icon() {
    let manifest_dir = std::env::var("CARGO_MANIFEST_DIR").expect("cargo sets CARGO_MANIFEST_DIR");
    let file = std::path::Path::new(&manifest_dir)
        .join("..")
        .join("rafx")
        .join("rafx.ico");
    println!("cargo:rerun-if-changed={}", file.display());
    let Ok(ico) = std::fs::read(&file) else { return };
    let word = |at: usize| u16::from_le_bytes([ico[at], ico[at + 1]]) as usize;
    let long = |at: usize| u32::from_le_bytes([ico[at], ico[at + 1], ico[at + 2], ico[at + 3]]) as usize;
    if ico.len() < 6 || word(0) != 0 || word(2) != 1 || ico.len() < 6 + 16 * word(4) {
        return;
    }
    fn entry(out: &mut Vec<u8>, kind: u16, id: u16, data: &[u8]) {
        out.extend((data.len() as u32).to_le_bytes());
        out.extend(32u32.to_le_bytes());
        for n in [0xFFFF, kind, 0xFFFF, id] {
            out.extend(n.to_le_bytes());
        }
        out.extend(0u32.to_le_bytes());
        out.extend(0x1030u16.to_le_bytes());
        out.extend(0x0409u16.to_le_bytes());
        out.extend([0u8; 8]);
        out.extend(data);
        while !out.len().is_multiple_of(4) {
            out.push(0);
        }
    }
    let mut res = Vec::new();
    entry(&mut res, 0, 0, &[]);
    let count = word(4);
    let mut group = ico[..6].to_vec();
    for i in 0..count {
        let at = 6 + 16 * i;
        let (size, offset) = (long(at + 8), long(at + 12));
        let Some(picture) = ico.get(offset..offset + size) else {
            return;
        };
        entry(&mut res, 3, i as u16 + 1, picture);
        group.extend(&ico[at..at + 12]);
        group.extend((i as u16 + 1).to_le_bytes());
    }
    entry(&mut res, 14, 1, &group);
    let out = std::path::Path::new(&std::env::var("OUT_DIR").expect("cargo sets OUT_DIR"))
        .join("rafx-launcher-icon.res");
    std::fs::write(&out, res).expect("icon resource written to OUT_DIR");
    println!("cargo:rustc-link-arg-bins={}", out.display());
}
