//! Discord Rich Presence over its local IPC pipe: "Port Rafx" and the
//! repository, with Kuromi's picture and a download button.

use std::io::Write;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

/// The Rafx Discord application: its Rich Presence art and the repository
/// button are configured there. Built in, not asked of the player.
pub const APP_ID: &str = "1580155602326396961";

/// What the presence shows.
#[derive(Clone, Default)]
pub struct Activity {
    pub details: String,
    pub state: String,
    /// The asset key uploaded to the Discord application, and its tooltip.
    pub image: String,
    pub image_text: String,
    pub button_label: String,
    pub button_url: String,
    /// When the session began, Unix milliseconds (Discord counts up from it).
    pub start_ms: u64,
}

enum Command {
    Set(Activity),
    Clear,
}

/// The handle the launcher keeps: everything happens on its own thread, so
/// a Discord that is closed, opened or restarted never holds the UI.
pub struct Discord {
    tx: Sender<Command>,
}

impl Discord {
    pub fn start() -> Discord {
        let (tx, rx) = channel();
        let _ = std::thread::Builder::new()
            .name("rafx-discord".into())
            .spawn(move || run(rx));
        Discord { tx }
    }

    pub fn set(&self, activity: Activity) {
        let _ = self.tx.send(Command::Set(activity));
    }

    pub fn clear(&self) {
        let _ = self.tx.send(Command::Clear);
    }
}

pub fn unix_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

fn connect() -> Option<std::fs::File> {
    (0..10).find_map(|i| {
        std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(format!(r"\\.\pipe\discord-ipc-{i}"))
            .ok()
    })
}

fn send(pipe: &mut std::fs::File, opcode: u32, payload: &Value) -> std::io::Result<()> {
    let text = payload.to_string();
    pipe.write_all(&opcode.to_le_bytes())?;
    pipe.write_all(&(text.len() as u32).to_le_bytes())?;
    pipe.write_all(text.as_bytes())?;
    pipe.flush()
}

fn run(rx: Receiver<Command>) {
    let mut wanted: Option<Activity> = None;
    let mut pipe: Option<std::fs::File> = None;
    let mut nonce = 0u64;
    let mut retry_at: Option<Instant> = None;
    loop {
        let wait = if wanted.is_some() { Duration::from_secs(5) } else { Duration::from_secs(3600) };
        match rx.recv_timeout(wait) {
            Ok(Command::Set(activity)) => wanted = Some(activity),
            Ok(Command::Clear) => {
                wanted = None;
                if let Some(p) = &mut pipe {
                    let payload = json!({
                        "cmd": "SET_ACTIVITY",
                        "args": { "pid": std::process::id(), "activity": Value::Null },
                        "nonce": format!("rafx-{nonce}"),
                    });
                    nonce += 1;
                    let _ = send(p, 1, &payload);
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return,
        }
        if wanted.is_none() {
            continue;
        }
        if pipe.is_none() {
            if retry_at.is_some_and(|at| at > Instant::now()) {
                continue;
            }
            let Some(mut p) = connect() else {
                retry_at = Some(Instant::now() + Duration::from_secs(10));
                continue;
            };
            if send(&mut p, 0, &json!({ "v": 1, "client_id": APP_ID })).is_err() {
                retry_at = Some(Instant::now() + Duration::from_secs(10));
                continue;
            }
            pipe = Some(p);
        }
        let activity = wanted.as_ref().expect("checked above");
        let payload = json!({
            "cmd": "SET_ACTIVITY",
            "args": { "pid": std::process::id(), "activity": activity_json(activity) },
            "nonce": format!("rafx-{}-{nonce}", std::process::id()),
        });
        nonce += 1;
        if let Some(p) = &mut pipe {
            if send(p, 1, &payload).is_err() {
                pipe = None;
                retry_at = Some(Instant::now() + Duration::from_secs(10));
            }
        }
    }
}

fn activity_json(a: &Activity) -> Value {
    let mut map = serde_json::Map::new();
    if !a.details.is_empty() {
        map.insert("details".into(), json!(a.details));
    }
    if !a.state.is_empty() {
        map.insert("state".into(), json!(a.state));
    }
    if !a.image.is_empty() {
        map.insert(
            "assets".into(),
            json!({ "large_image": a.image, "large_text": a.image_text }),
        );
    }
    if !a.button_url.is_empty() {
        map.insert(
            "buttons".into(),
            json!([{ "label": a.button_label, "url": a.button_url }]),
        );
    }
    if a.start_ms > 0 {
        map.insert("timestamps".into(), json!({ "start": a.start_ms }));
    }
    Value::Object(map)
}
