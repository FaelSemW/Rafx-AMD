//! The runtime the launcher carries: when it is packaged with one, it is
//! unpacked beside the user's data on the first start, so one exe is enough.

mod embedded {
    include!(concat!(env!("OUT_DIR"), "/bundle.rs"));
}

use crate::settings::base_dir;

/// Unpacks the carried runtime and its files when this build differs from
/// the one already unpacked (a stamp file remembers it).
pub fn ensure_runtime() {
    if embedded::FILES.is_empty() {
        return;
    }
    let dir = base_dir().join("bin-amd");
    let stamp_file = dir.join("runtime.stamp");
    let stamp = format!("{:016x}", embedded::STAMP);
    if std::fs::read_to_string(&stamp_file).is_ok_and(|s| s.trim() == stamp) {
        return;
    }
    let _ = std::fs::create_dir_all(&dir);
    let mut wrote_runtime = true;
    for (name, bytes) in embedded::FILES {
        let path = dir.join(name);
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if std::fs::write(&path, bytes).is_err() {
            wrote_runtime = false;
        }
    }
    // A runtime in use cannot be replaced: the stamp waits for the next start.
    if wrote_runtime {
        let _ = std::fs::write(stamp_file, stamp);
    }
}

/// The unpacked runtime, when this launcher carries one.
pub fn runtime(name: &str) -> Option<std::path::PathBuf> {
    if !embedded::FILES.iter().any(|(file, _)| *file == name) {
        return None;
    }
    let exe = base_dir().join("bin-amd").join(name);
    exe.is_file().then_some(exe)
}
