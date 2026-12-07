//! rafx.exe exports `D3D12SDKVersion` and `D3D12SDKPath` (main.rs): Windows'
//! Direct3D 12 reads them from the process's executable to load Microsoft's
//! newer runtime from `D3D12\` beside it. An executable exports nothing by
//! itself, so the linker is told to.
//!
//! Direct3D 12 reads `D3D12SDKVersion` when `d3d12.dll` is loaded. Imported the
//! usual way, it is loaded before `main` runs, so the version `main` sets from
//! the `D3D12` folder (or Windows' own, without one) came too late and every
//! start asked for 614. Loaded on its first use instead, it reads that version.
//!
//! `/EXPORT:` and `/DELAYLOAD:` are MSVC's. A GNU linker takes the same two
//! names from a module definition file, and exporting them there also keeps
//! them from `--gc-sections`; without it the executable's export directory is
//! empty, Windows never sees a version, and every start asks its own Direct3D
//! 12 for shader model 6.6 — which Windows 10's stops at 6.5, so the game is
//! refused before a frame is drawn. `d3d12.dll` is imported the usual way
//! there: loaded before `main`, it reads the 614 the static starts with, which
//! is the version the `D3D12` folder holds.
//!
//! The program's icon (`rafx.ico` beside this file, when there is one) goes in as a compiled
//! resource file written here, so no resource compiler is needed. It is the icon of the file
//! in Explorer and on the taskbar; a launcher that starts rafx.exe shows its own.
fn main() {
    embed_beta_bundle();
    match std::env::var("CARGO_CFG_TARGET_ENV").as_deref() {
        Ok("msvc") => {
            icon();
            println!("cargo:rustc-link-arg-bins=/EXPORT:D3D12SDKVersion,DATA");
            println!("cargo:rustc-link-arg-bins=/EXPORT:D3D12SDKPath,DATA");
            println!("cargo:rustc-link-arg-bins=/DELAYLOAD:d3d12.dll");
            println!("cargo:rustc-link-arg-bins=delayimp.lib");
        }
        _ => {
            let out = std::env::var("OUT_DIR").expect("cargo sets OUT_DIR");
            let def = std::path::Path::new(&out).join("rafx-exports.def");
            std::fs::write(&def, "EXPORTS\nD3D12SDKVersion DATA\nD3D12SDKPath DATA\n")
                .expect("the .def is written into OUT_DIR");
            println!("cargo:rustc-link-arg-bins={}", def.display());
        }
    }
}
/// Writes `rafx.ico` as a `.res` (an empty first entry, each picture as RT_ICON, then the
/// RT_GROUP_ICON that lists them) and hands it to the linker.
fn icon() {
    let dir = std::env::var("CARGO_MANIFEST_DIR").expect("cargo sets CARGO_MANIFEST_DIR");
    let file = std::path::Path::new(&dir).join("rafx.ico");
    println!("cargo:rerun-if-changed={}", file.display());
    let Ok(ico) = std::fs::read(&file) else { return };
    let word = |at: usize| u16::from_le_bytes([ico[at], ico[at + 1]]) as usize;
    let long = |at: usize| u32::from_le_bytes([ico[at], ico[at + 1], ico[at + 2], ico[at + 3]]) as usize;
    if ico.len() < 6 || word(0) != 0 || word(2) != 1 || ico.len() < 6 + 16 * word(4) {
        println!("cargo:warning=rafx.ico is not an icon file: no icon");
        return;
    }
    fn entry(out: &mut Vec<u8>, kind: u16, id: u16, data: &[u8]) {
        out.extend((data.len() as u32).to_le_bytes());
        out.extend(32u32.to_le_bytes());
        for n in [0xFFFF, kind, 0xFFFF, id] {
            out.extend(n.to_le_bytes());
        }
        out.extend(0u32.to_le_bytes()); // data version
        out.extend(0x1030u16.to_le_bytes()); // moveable, pure, discardable
        out.extend(0x0409u16.to_le_bytes()); // language
        out.extend([0u8; 8]); // version, characteristics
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
            println!("cargo:warning=rafx.ico is cut short: no icon");
            return;
        };
        entry(&mut res, 3, i as u16 + 1, picture);
        group.extend(&ico[at..at + 12]);
        group.extend((i as u16 + 1).to_le_bytes());
    }
    entry(&mut res, 14, 1, &group);
    let out = std::path::Path::new(&std::env::var("OUT_DIR").expect("cargo sets OUT_DIR")).join("rafx-icon.res");
    std::fs::write(&out, res).expect("the .res is written into OUT_DIR");
    println!("cargo:rustc-link-arg-bins={}", out.display());
}

fn collect_files(root: &std::path::Path, rel_prefix: &str, out: &mut Vec<(String, Vec<u8>)>) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    let mut paths: Vec<std::path::PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();
    for path in paths {
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let rel = if rel_prefix.is_empty() {
            name.to_owned()
        } else {
            format!("{rel_prefix}/{name}")
        };
        if path.is_dir() {
            collect_files(&path, &rel, out);
        } else if path.is_file()
            && let Ok(bytes) = std::fs::read(&path)
        {
            out.push((rel, bytes));
        }
    }
}

/// Packs `rafxbeta.exe` and `shader-replace/` (when built under `beta/target/`)
/// into a single zlib-compressed bundle inside `OUT_DIR` so `rafx.exe` works standalone
/// on any PC without shipping a second `.exe`.
fn embed_beta_bundle() {
    let manifest_dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let repo = manifest_dir.join("..").join("..");
    let candidates = [
        (
            repo.join("beta").join("target").join("release").join("rafxbeta.exe"),
            repo.join("beta").join("target").join("shader-replace"),
        ),
        (
            repo.join("target").join("release").join("beta").join("rafxbeta.exe"),
            repo.join("target").join("release").join("beta").join("shader-replace"),
        ),
    ];
    let found = candidates.iter().find(|(exe, shaders)| exe.is_file() && shaders.is_dir());
    let out_dir = std::path::PathBuf::from(std::env::var("OUT_DIR").expect("cargo sets OUT_DIR"));
    let out_file = out_dir.join("rafxbeta-bundle.bin");
    let stamp_file = out_dir.join("rafxbeta-bundle.stamp");

    let Some((exe_path, shaders_dir)) = found else {
        println!("cargo:rerun-if-changed={}", candidates[0].0.display());
        println!("cargo:rerun-if-changed={}", candidates[1].0.display());
        let _ = std::fs::write(&out_file, []);
        return;
    };

    println!("cargo:rerun-if-changed={}", exe_path.display());
    println!("cargo:rerun-if-changed={}", shaders_dir.display());

    let meta_stamp = |p: &std::path::Path| -> (u64, u128) {
        std::fs::metadata(p).map_or((0, 0), |m| {
            let t = m
                .modified()
                .ok()
                .and_then(|ts| ts.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_nanos());
            (m.len(), t)
        })
    };
    let exe_dir = exe_path.parent().unwrap_or(repo.as_path());
    let pb_bin = repo.join("Projeto Burro").join("bin");
    let (exe_len, exe_mod) = meta_stamp(exe_path);
    let mut entries: Vec<(String, Vec<u8>)> = Vec::new();
    let exe_bytes = std::fs::read(exe_path).expect("read rafxbeta.exe for embedding");
    entries.push(("rafxbeta.exe".to_owned(), exe_bytes));

    for rel in [
        "msvcp140.dll",
        "vcruntime140.dll",
        "vcruntime140_1.dll",
        "D3D12/D3D12Core.dll",
    ] {
        let cand = [exe_dir.join(rel), pb_bin.join(rel)]
            .into_iter()
            .find(|p| p.is_file());
        if let Some(p) = cand
            && let Ok(bytes) = std::fs::read(&p)
        {
            println!("cargo:rerun-if-changed={}", p.display());
            entries.push((rel.to_owned(), bytes));
        }
    }

    collect_files(shaders_dir, "shader-replace", &mut entries);
    let total_raw: usize = entries.iter().map(|(_, b)| b.len()).sum();
    let stamp = format!("{exe_len}:{exe_mod}:{}:{total_raw}", entries.len());

    if out_file.is_file() && std::fs::read_to_string(&stamp_file).ok().as_deref() == Some(stamp.as_str()) {
        return;
    }

    let mut raw = Vec::with_capacity(total_raw + entries.len() * 64 + 8);
    raw.extend_from_slice(&(entries.len() as u32).to_le_bytes());
    for (rel, data) in &entries {
        let rel_b = rel.as_bytes();
        raw.extend_from_slice(&(rel_b.len() as u16).to_le_bytes());
        raw.extend_from_slice(rel_b);
        raw.extend_from_slice(&(data.len() as u64).to_le_bytes());
        raw.extend_from_slice(data);
    }

    let mut comp_buf = vec![0u8; zlib_rs::compress_bound(raw.len())];
    let config = zlib_rs::DeflateConfig::new(6);
    let (packed, rc) = zlib_rs::compress_slice(&mut comp_buf, &raw, config);
    assert_eq!(rc, zlib_rs::ReturnCode::Ok, "failed to compress RafxBeta bundle");

    let mut bundle = Vec::with_capacity(12 + packed.len());
    bundle.extend_from_slice(b"RFXB");
    bundle.extend_from_slice(&(raw.len() as u64).to_le_bytes());
    bundle.extend_from_slice(packed);

    std::fs::write(&out_file, &bundle).expect("write rafxbeta-bundle.bin");
    let _ = std::fs::write(&stamp_file, stamp);
}
