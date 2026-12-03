//! What a PC keeps from before the project was renamed (`victory` -> `darner` -> `Rafx`):
//! settings beginning `DARNER_` / `VICTORY_` and folders `%LOCALAPPDATA%\darner` / `victory`.
//! [`carry_over`] runs once at the very start so a player's settings, saves and shader cache
//! are found under `%LOCALAPPDATA%\Rafx` / `RAFX_*`, and older scripts keep working.

use std::path::{Path, PathBuf};

const OLD_PREFIXES: &[&str] = &["DARNER_", "VICTORY_"];
const NEW_PREFIX: &str = "RAFX_";
const OLD_NAMES: &[&str] = &["darner", "victory"];
const NEW_NAME: &str = "Rafx";

/// `text` (a settings file) with every line that sets an old name setting the new one.
pub fn new_names(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 64);
    for line in text.split_inclusive('\n') {
        let indent = line.len() - line.trim_start().len();
        if let Some(rest) = OLD_PREFIXES.iter().find_map(|p| line[indent..].strip_prefix(p)) {
            out.push_str(&line[..indent]);
            out.push_str(NEW_PREFIX);
            out.push_str(rest);
        } else {
            out.push_str(line);
        }
    }
    out
}

/// The old names of this start, given their new ones:
/// - every `DARNER_X` / `VICTORY_X` in the environment is also `RAFX_X`, unless that is set;
/// - `%LOCALAPPDATA%\darner` or `%LOCALAPPDATA%\victory` becomes `%LOCALAPPDATA%\Rafx`
///   (moved whole, never copied, leaving a junction link so older tools still find it);
/// - `darner-settings.txt` / `victory-settings.txt` is copied to `rafx-settings.txt`.
///
/// Call before any other thread is started and before anything reads a setting.
pub fn carry_over() {
    carry_over_with(true);
}

/// [`carry_over`], with the folder move only when `move_folder`.
pub fn carry_over_with(move_folder: bool) {
    let old: Vec<(String, std::ffi::OsString)> = std::env::vars_os()
        .filter_map(|(k, v)| {
            let s = k.to_str()?;
            let rest = OLD_PREFIXES.iter().find_map(|p| s.strip_prefix(p))?.to_owned();
            Some((format!("{NEW_PREFIX}{rest}"), v))
        })
        .collect();
    for (name, value) in old {
        if std::env::var_os(&name).is_none() {
            // SAFETY: called before any other thread is started.
            unsafe { std::env::set_var(name, value) };
        }
    }
    let home = match crate::config::home_override() {
        Some(home) => home,
        None => {
            let Some(base) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) else { return };
            if !move_folder {
                return;
            }
            for old_name in OLD_NAMES {
                move_home(&base.join(old_name), &base.join(NEW_NAME));
            }
            base.join(NEW_NAME)
        }
    };
    carry_settings(&home);
}

fn move_home(old: &Path, new: &Path) {
    if new.exists() || !old.is_dir() {
        return;
    }
    if std::fs::rename(old, new).is_ok() {
        link(old, new);
    } else {
        link(new, old);
    }
}

/// `at` made a folder link (a junction, which needs no rights) to `to`. Best effort.
fn link(at: &Path, to: &Path) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let _ = std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .arg(at)
            .arg(to)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .status();
    }
    #[cfg(not(windows))]
    let _ = (at, to);
}

fn carry_settings(home: &Path) {
    let new = home.join("rafx-settings.txt");
    if new.exists() {
        return;
    }
    for old_name in OLD_NAMES {
        let old = home.join(format!("{old_name}-settings.txt"));
        if let Ok(text) = std::fs::read_to_string(&old) {
            let _ = std::fs::write(&new, new_names(&text));
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_setting_names_become_the_new_ones() {
        let text = "VICTORY_MENU_RES=1440\r\n  DARNER_TEX_PARK=1\n# VICTORY_NOTE\nOTHER=VICTORY_X\nRAFX_A=2";
        assert_eq!(
            new_names(text),
            "RAFX_MENU_RES=1440\r\n  RAFX_TEX_PARK=1\n# VICTORY_NOTE\nOTHER=VICTORY_X\nRAFX_A=2"
        );
    }

    #[test]
    fn an_old_settings_file_is_copied_once_and_kept() {
        let dir = tempfile::tempdir().unwrap();
        let old = dir.path().join("darner-settings.txt");
        let new = dir.path().join("rafx-settings.txt");
        std::fs::write(&old, "DARNER_MENU_RES=4k\n").unwrap();
        carry_settings(dir.path());
        assert_eq!(std::fs::read_to_string(&new).unwrap(), "RAFX_MENU_RES=4k\n");
        assert!(old.is_file());
        std::fs::write(&new, "RAFX_MENU_RES=1440\n").unwrap();
        carry_settings(dir.path());
        assert_eq!(std::fs::read_to_string(&new).unwrap(), "RAFX_MENU_RES=1440\n");
    }

    #[test]
    fn the_old_folder_is_moved_whole_and_only_when_there_is_no_new_one() {
        let dir = tempfile::tempdir().unwrap();
        let (old, new) = (dir.path().join("darner"), dir.path().join("Rafx"));
        std::fs::create_dir_all(old.join("data")).unwrap();
        std::fs::write(old.join("data").join("save"), b"1").unwrap();
        move_home(&old, &new);
        assert_eq!(std::fs::read(new.join("data").join("save")).unwrap(), b"1");
        // A second start changes nothing.
        move_home(&old, &new);
        assert_eq!(std::fs::read(new.join("data").join("save")).unwrap(), b"1");
    }
}
