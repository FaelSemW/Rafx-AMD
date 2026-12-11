fn main() {
    println!("cargo:rerun-if-changed=assets/kuromi.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/kuromi.ico");
        res.set("ProductName", "Rafx");
        res.set("FileDescription", "Rafx: the launcher");
        let _ = res.compile();
    }
    bundle();
}

/// The runtime, shaders and DLLs this launcher carries when packaged:
/// everything under `RAFX_RUNTIME_DIR` (see `package.ps1`). Without it the
/// launcher runs the runtime beside it.
fn bundle() {
    println!("cargo:rerun-if-env-changed=RAFX_RUNTIME_DIR");
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR")).join("bundle.rs");
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let mut files: Vec<(String, std::path::PathBuf)> = Vec::new();
    if let Some(dir) = std::env::var_os("RAFX_RUNTIME_DIR")
        .map(std::path::PathBuf::from)
        .filter(|p| p.is_dir())
    {
        walk(&dir, &dir, &mut files);
    }
    files.sort();
    let mut entries = Vec::new();
    for (name, path) in &files {
        let bytes = std::fs::read(path).expect("a bundled file reads");
        eat(&mut hash, name.as_bytes());
        eat(&mut hash, &bytes);
        println!("cargo:rerun-if-changed={}", path.display());
        entries.push(format!("({name:?}, include_bytes!({path:?}) as &[u8])"));
    }
    let mut src = format!("pub const STAMP: u64 = {hash:#018x};\n");
    src.push_str(&format!("pub static FILES: &[(&str, &[u8])] = &[{}];\n", entries.join(", ")));
    std::fs::write(out, src).expect("bundle.rs is written");
}

fn eat(hash: &mut u64, bytes: &[u8]) {
    for &b in bytes {
        *hash = (*hash ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
    }
}

fn walk(root: &std::path::Path, dir: &std::path::Path, out: &mut Vec<(String, std::path::PathBuf)>) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk(root, &path, out);
        } else {
            let name = path.strip_prefix(root).unwrap_or(&path).to_string_lossy().replace('\\', "/");
            out.push((name, path));
        }
    }
}
