//! `rafxbeta zip-logs`: bundles the latest logs and settings into a single `.zip`
//! with the Windows username stripped out for safe bug reporting.

use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};

fn sanitize_text(input: &str) -> String {
    let mut out = input.to_owned();
    if let Ok(user) = std::env::var("USERNAME") {
        if user.len() >= 2 {
            out = out.replace(&format!("C:\\Users\\{user}"), "C:\\Users\\<user>");
            out = out.replace(&format!("c:\\users\\{user}"), "c:\\users\\<user>");
            out = out.replace(&format!("C:/Users/{user}"), "C:/Users/<user>");
        }
    }
    out
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc ^= u32::from(b);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

/// Writes a standard uncompressed (Store) ZIP file containing `(name, bytes)` entries.
fn write_zip(dest: &Path, entries: &[(String, Vec<u8>)]) -> Result<()> {
    let mut f = File::create(dest).with_context(|| format!("creating {}", dest.display()))?;
    let mut central = Vec::new();
    let mut offset = 0u32;

    for (name, data) in entries {
        let name_bytes = name.as_bytes();
        let crc = crc32(data);
        let size = data.len() as u32;

        // Local file header
        let mut local = Vec::with_capacity(30 + name_bytes.len());
        local.extend_from_slice(&0x0403_4B50u32.to_le_bytes());
        local.extend_from_slice(&20u16.to_le_bytes()); // version needed
        local.extend_from_slice(&0u16.to_le_bytes()); // flags
        local.extend_from_slice(&0u16.to_le_bytes()); // method = Store
        local.extend_from_slice(&0u16.to_le_bytes()); // mod time
        local.extend_from_slice(&0u16.to_le_bytes()); // mod date
        local.extend_from_slice(&crc.to_le_bytes());
        local.extend_from_slice(&size.to_le_bytes());
        local.extend_from_slice(&size.to_le_bytes());
        local.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        local.extend_from_slice(&0u16.to_le_bytes()); // extra len
        local.extend_from_slice(name_bytes);

        f.write_all(&local)?;
        f.write_all(data)?;

        // Central directory header
        central.extend_from_slice(&0x0201_4B50u32.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes()); // version made by
        central.extend_from_slice(&20u16.to_le_bytes()); // version needed
        central.extend_from_slice(&0u16.to_le_bytes()); // flags
        central.extend_from_slice(&0u16.to_le_bytes()); // method = Store
        central.extend_from_slice(&0u16.to_le_bytes()); // mod time
        central.extend_from_slice(&0u16.to_le_bytes()); // mod date
        central.extend_from_slice(&crc.to_le_bytes());
        central.extend_from_slice(&size.to_le_bytes());
        central.extend_from_slice(&size.to_le_bytes());
        central.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes()); // extra len
        central.extend_from_slice(&0u16.to_le_bytes()); // comment len
        central.extend_from_slice(&0u16.to_le_bytes()); // disk start
        central.extend_from_slice(&0u16.to_le_bytes()); // internal attrs
        central.extend_from_slice(&0u32.to_le_bytes()); // external attrs
        central.extend_from_slice(&offset.to_le_bytes());
        central.extend_from_slice(name_bytes);

        offset = offset.wrapping_add((local.len() + data.len()) as u32);
    }

    let cd_offset = offset;
    let cd_size = central.len() as u32;
    f.write_all(&central)?;

    // End of central directory record
    let count = entries.len() as u16;
    f.write_all(&0x0605_4B50u32.to_le_bytes())?;
    f.write_all(&0u16.to_le_bytes())?;
    f.write_all(&0u16.to_le_bytes())?;
    f.write_all(&count.to_le_bytes())?;
    f.write_all(&count.to_le_bytes())?;
    f.write_all(&cd_size.to_le_bytes())?;
    f.write_all(&cd_offset.to_le_bytes())?;
    f.write_all(&0u16.to_le_bytes())?;
    Ok(())
}

fn read_tail_sanitized(path: &Path, max_bytes: usize) -> Option<Vec<u8>> {
    let raw = fs::read(path).ok()?;
    let slice = if raw.len() > max_bytes {
        let start = raw.len() - max_bytes;
        &raw[start..]
    } else {
        raw.as_slice()
    };
    let text = String::from_utf8_lossy(slice);
    let prefix = if raw.len() > max_bytes {
        format!("[...truncated earlier {} KB...]\n", (raw.len() - max_bytes) / 1024)
    } else {
        String::new()
    };
    let clean = sanitize_text(&format!("{prefix}{text}"));
    Some(clean.into_bytes())
}

fn cache_summary_text(cache_dir: &Path) -> Option<String> {
    if !cache_dir.is_dir() {
        return None;
    }
    let mut files = 0usize;
    let mut bytes = 0u64;
    let mut stack = vec![cache_dir.to_path_buf()];
    while let Some(dir) = stack.pop() {
        if let Ok(rd) = fs::read_dir(&dir) {
            for ent in rd.flatten() {
                let p = ent.path();
                if ent.file_type().is_ok_and(|t| t.is_dir()) {
                    stack.push(p);
                } else if let Ok(meta) = ent.metadata() {
                    files += 1;
                    bytes = bytes.saturating_add(meta.len());
                }
            }
        }
    }
    Some(sanitize_text(&format!(
        "cache_dir={}\nfiles={files}\ntotal_mb={}\n",
        cache_dir.display(),
        bytes / (1024 * 1024)
    )))
}

fn collect_zip_entries(
    root: &Path,
    bin_dir: &Path,
    beta_home: Option<&Path>,
    data_dir: &Path,
    cache_dir: &Path,
) -> Vec<(String, Vec<u8>)> {
    const MAX_LOG_BYTES: usize = 8 * 1024 * 1024;
    const MAX_LOG_FILES: usize = 16;

    let mut entries: Vec<(String, Vec<u8>)> = Vec::new();
    let mut add_file = |zip_name: String, path: &Path| {
        if let Some(bytes) = read_tail_sanitized(path, MAX_LOG_BYTES) {
            entries.push((zip_name, bytes));
        }
    };

    // 1. logs\*.log beside rafxbeta and in %LOCALAPPDATA%\RafxBeta\logs (newest first)
    let mut log_dirs = Vec::new();
    if let Some(home) = beta_home {
        log_dirs.push(home.join("logs"));
    }
    log_dirs.push(root.join("logs"));
    log_dirs.push(bin_dir.join("logs"));

    let mut seen = std::collections::HashSet::new();
    let mut candidates: Vec<(String, PathBuf)> = Vec::new();
    for dir in log_dirs {
        if let Ok(rd) = fs::read_dir(&dir) {
            for ent in rd.flatten() {
                let p = ent.path();
                if p.is_file() && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("log"))
                    && let Some(name) = p.file_name().map(|n| n.to_string_lossy().into_owned())
                {
                    let key = format!("logs/{name}");
                    if seen.insert(key.clone()) {
                        candidates.push((key, p));
                    }
                }
            }
        }
    }
    candidates.sort_by(|a, b| b.0.cmp(&a.0));
    for (key, path) in candidates.into_iter().take(MAX_LOG_FILES) {
        add_file(key, &path);
    }

    // 2. options.ini, controls.ini & rafxbeta-launcher.txt
    for name in ["options.ini", "controls.ini", "rafxbeta-launcher.txt"] {
        let candidate = beta_home
            .map(|h| h.join(name))
            .filter(|p| p.is_file())
            .unwrap_or_else(|| root.join(name));
        if candidate.is_file() {
            add_file(name.to_owned(), &candidate);
        }
    }

    // 3. data\stalls.log + data\*\crashes.log & settings.ini
    let stalls = data_dir.join("stalls.log");
    if stalls.is_file() {
        add_file("data/stalls.log".to_owned(), &stalls);
    }
    if let Ok(rd) = fs::read_dir(data_dir) {
        for ent in rd.flatten() {
            let sub = ent.path();
            if sub.is_dir() {
                let title_id = sub.file_name().unwrap_or_default().to_string_lossy();
                for fname in ["crashes.log", "settings.ini"] {
                    let p = sub.join(fname);
                    if p.is_file() {
                        add_file(format!("data/{title_id}/{fname}"), &p);
                    }
                }
            }
        }
    }

    if let Some(summary) = cache_summary_text(cache_dir) {
        entries.push(("cache-summary.txt".to_owned(), summary.into_bytes()));
    }

    entries
}

pub fn run() -> Result<()> {
    let exe = std::env::current_exe().context("locating rafxbeta.exe")?;
    let bin_dir = exe.parent().unwrap_or_else(|| Path::new("."));
    let root = bin_dir.parent().unwrap_or(bin_dir);

    let beta_home = rafxbeta_core::config::home_dir().ok();
    let data_dir = std::env::var_os("RAFXBETA_DATA_DIR")
        .map(PathBuf::from)
        .or_else(|| beta_home.as_ref().map(|h| h.join("data")))
        .unwrap_or_else(|| root.join("data"));
    let cache_dir = std::env::var_os("RAFXBETA_CACHE_DIR")
        .map(PathBuf::from)
        .or_else(|| beta_home.as_ref().map(|h| h.join("cache")))
        .unwrap_or_else(|| root.join("cache"));

    let entries = collect_zip_entries(root, bin_dir, beta_home.as_deref(), &data_dir, &cache_dir);

    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let out_dir = if let Some(home) = beta_home {
        let logs = home.join("logs");
        let _ = fs::create_dir_all(&logs);
        logs
    } else if root.join("logs").is_dir() {
        root.join("logs")
    } else {
        root.to_path_buf()
    };
    let zip_path = out_dir.join(format!("rafxbeta-logs-{stamp}.zip"));
    write_zip(&zip_path, &entries)?;

    for (name, _) in &entries {
        println!("in the zip: {name}");
    }
    if entries.is_empty() {
        println!("No log files found yet.");
    }
    let kb = fs::metadata(&zip_path).map_or(0, |m| m.len()).div_ceil(1024);
    println!("Logs zipped ({kb} KB, Windows username stripped): {}", zip_path.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::collect_zip_entries;
    use std::fs;

    #[test]
    fn collects_play_logs_stalls_launcher_cfg_and_cache_summary() {
        let base = std::env::temp_dir().join(format!("rafxbeta-ziptest-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let home = base.join("home");
        let logs = home.join("logs");
        let data = home.join("data");
        let title_data = data.join("7952987A");
        let cache = home.join("cache");
        fs::create_dir_all(&logs).unwrap();
        fs::create_dir_all(&title_data).unwrap();
        fs::create_dir_all(&cache).unwrap();

        fs::write(logs.join("rafxbeta-play-1.log"), b"ok \xFF\xFE line\n").unwrap();
        fs::write(logs.join("rafxbeta-launcher.log"), b"nv-profile ok\n").unwrap();
        fs::write(home.join("rafxbeta-launcher.txt"), b"BETA_CONSOLE=series-s\n").unwrap();
        fs::write(data.join("stalls.log"), b"stall 12ms\n").unwrap();
        fs::write(title_data.join("settings.ini"), b"fps = 30\n").unwrap();
        fs::write(cache.join("pso.bin"), vec![1u8; 2048]).unwrap();

        let entries = collect_zip_entries(&base, &base, Some(&home), &data, &cache);
        let names: Vec<&str> = entries.iter().map(|(n, _)| n.as_str()).collect();
        assert!(names.contains(&"logs/rafxbeta-play-1.log"));
        assert!(names.contains(&"logs/rafxbeta-launcher.log"));
        assert!(names.contains(&"rafxbeta-launcher.txt"));
        assert!(names.contains(&"data/stalls.log"));
        assert!(names.contains(&"data/7952987A/settings.ini"));
        assert!(names.contains(&"cache-summary.txt"));

        let _ = fs::remove_dir_all(&base);
    }
}
