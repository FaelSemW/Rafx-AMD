//! Finding `game_scarlett_master.exe` on the drives, away from the UI thread.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};

/// How deep under a drive root a title may sit and still be found.
const MAX_DEPTH: usize = 6;
/// How many folders one search visits before giving up.
const MAX_DIRS: usize = 200_000;

/// Folders a title is never in, or never allowed to be looked in.
const SKIP: &[&str] = &[
    "windows",
    "$recycle.bin",
    "system volume information",
    "recovery",
    "windowsapps",
    "node_modules",
    ".git",
    "target",
    "winsxs",
    "driverstore",
    "installer",
];

/// Starts a search in the background; the receiver gets the title executable
/// or `None` when there is none.
pub fn spawn_search() -> Receiver<Option<PathBuf>> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let _ = tx.send(search());
    });
    rx
}

/// Searches every drive, breadth first, for the title executable.
pub fn search() -> Option<PathBuf> {
    let mut queue: Vec<(PathBuf, usize)> = (b'A'..=b'Z')
        .map(|letter| PathBuf::from(format!("{}:\\", letter as char)))
        .filter(|root| root.is_dir())
        .map(|root| (root, 0))
        .collect();
    let mut visited = 0usize;
    let mut head = 0usize;
    while head < queue.len() {
        if visited >= MAX_DIRS {
            return None;
        }
        let (dir, depth) = std::mem::take(&mut queue[head]);
        head += 1;
        visited += 1;
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            let Ok(file_type) = entry.file_type() else { continue };
            let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
            if file_type.is_file() {
                if name == "game_scarlett_master.exe" {
                    return Some(entry.path());
                }
            } else if file_type.is_dir() && depth < MAX_DEPTH && !SKIP.contains(&name.as_str()) {
                queue.push((entry.path(), depth + 1));
            }
        }
    }
    None
}
