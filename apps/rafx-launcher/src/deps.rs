//! The AMD FidelityFX files the title needs for FSR, fetched from AMD's own
//! GitHub (the FidelityFX SDK) when the user asks, under AMD's licence.
//!
//! The same files and hashes as the package script this project was tested
//! with: `signedbin` of FidelityFX SDK v2.4.0. The game only loads them with
//! AMD's valid signature; each file is checked against its SHA-256.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::Sender;

/// The SDK version the hashes below are of.
const TAG: &str = "v2.4.0";

const BASE: &str = "https://raw.githubusercontent.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK";

/// The files the title loads, with the SHA-256 of the tested copies.
pub const FILES: [(&str, &str); 3] = [
    (
        "amd_fidelityfx_loader_dx12.dll",
        "E2191D3C0828BE45EB8AFFD4E3EC0378F2293ADC345B772A7170EDCF3B021ECB",
    ),
    (
        "amd_fidelityfx_upscaler_dx12.dll",
        "AAD4FCCCCB29084A655F9A4F9F613BD22C8C03FB4A0F8840148CC6543B4CCACE",
    ),
    (
        "amd_fidelityfx_framegeneration_dx12.dll",
        "E6843252F58B0341A0D80F6A20BC0D840643EE95BC48C22CAC08745344577BB6",
    ),
];

/// Where the files go: beside the unpacked runtime, where it looks for
/// `fsr\`.
pub fn fsr_dir() -> PathBuf {
    crate::settings::base_dir().join("bin-amd").join("fsr")
}

/// Whether all three files are there.
pub fn fsr_present() -> bool {
    FILES.iter().all(|(name, _)| fsr_dir().join(name).is_file())
}

fn url(path: &str) -> String {
    format!("{BASE}/{TAG}/Kits/FidelityFX/{path}")
}

/// Fetches the missing files (and AMD's licence) in a thread of its own,
/// reporting each step on `tx`. Existing files with the right hash are kept.
pub fn download_fsr(tx: Sender<String>) {
    std::thread::spawn(move || {
        let dir = fsr_dir();
        if std::fs::create_dir_all(&dir).is_err() {
            let _ = tx.send(format!("Não consegui criar {}", dir.display()));
            return;
        }
        let _ = tx.send(format!("AMD FidelityFX SDK {TAG}, de github.com/GPUOpen-LibrariesAndSDKs"));
        for (name, wanted) in FILES {
            let to = dir.join(name);
            if sha256(&to).as_deref() == Some(wanted) {
                let _ = tx.send(format!("{name}: já está lá"));
                continue;
            }
            let _ = tx.send(format!("Baixando {name}..."));
            let part = dir.join(format!("{name}.part"));
            match curl(&url(&format!("signedbin/{name}")), &part) {
                Ok(()) => {}
                Err(e) => {
                    let _ = std::fs::remove_file(&part);
                    let _ = tx.send(format!("Falhou: {e}"));
                    return;
                }
            }
            let got = sha256(&part).unwrap_or_default();
            if got != wanted {
                let _ = std::fs::remove_file(&part);
                let _ = tx.send(format!("{name}: o arquivo baixado não é o esperado (SHA-256 {got}); descartado"));
                return;
            }
            let _ = std::fs::rename(&part, &to);
            let size = std::fs::metadata(&to).map_or(0, |m| m.len());
            let _ = tx.send(format!("{name}: {:.1} MB ok", size as f64 / 1_048_576.0));
        }
        let licence = dir.join("amd-fidelityfx-license.md");
        if curl(&url("docs/license.md"), &licence).is_ok() {
            let _ = tx.send(format!("Licença da AMD: {}", licence.display()));
        }
        let _ = tx.send("FSR pronto; é usado na próxima vez que o jogo abrir.".to_owned());
    });
}

/// `curl.exe`, silently, into `to`.
fn curl(from: &str, to: &Path) -> Result<(), String> {
    let mut command = Command::new("curl.exe");
    command
        .args(["--location", "--fail", "--silent", "--show-error", "--output"])
        .arg(to)
        .arg(from)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    let status = command.status().map_err(|e| format!("curl.exe não abriu: {e}"))?;
    if status.success() { Ok(()) } else { Err(format!("curl.exe saiu com {status}")) }
}

/// The file's SHA-256, uppercase hex.
fn sha256(path: &Path) -> Option<String> {
    use sha2::{Digest, Sha256};
    let bytes = std::fs::read(path).ok()?;
    let digest = Sha256::digest(&bytes);
    Some(digest.iter().map(|b| format!("{b:02X}")).collect())
}

/// The NVIDIA Streamline release the DLSS files come from.
const DLSS_TAG: &str = "v2.14.16";
const DLSS_URL: &str =
    "https://github.com/NVIDIA-RTX/Streamline/releases/download/v2.14.16/streamline-sdk-v2.14.16.zip";

/// The files DLSS and its frame generation load.
const DLSS_FILES: [&str; 8] = [
    "sl.interposer.dll",
    "sl.common.dll",
    "sl.dlss.dll",
    "sl.dlss_g.dll",
    "sl.reflex.dll",
    "sl.pcl.dll",
    "nvngx_dlss.dll",
    "nvngx_dlssg.dll",
];

/// Where the DLSS files go: `dlss\` beside the unpacked runtime.
pub fn dlss_dir() -> PathBuf {
    crate::settings::base_dir().join("bin-amd").join("dlss")
}

/// Whether DLSS and its frame generation are there.
pub fn dlss_present() -> bool {
    ["nvngx_dlss.dll", "nvngx_dlssg.dll"].iter().all(|name| dlss_dir().join(name).is_file())
}

/// Fetches the DLSS files from NVIDIA's own GitHub in a thread of its own,
/// reporting each step on `tx`.
pub fn download_dlss(tx: Sender<String>) {
    std::thread::spawn(move || {
        let dir = dlss_dir();
        if std::fs::create_dir_all(&dir).is_err() {
            let _ = tx.send(format!("Não consegui criar {}", dir.display()));
            return;
        }
        let _ = tx.send(format!("NVIDIA Streamline {DLSS_TAG}, de github.com/NVIDIA-RTX/Streamline"));
        if dlss_present() {
            let _ = tx.send("DLSS já está lá".to_owned());
            return;
        }
        let zip = std::env::temp_dir().join("rafx-streamline.zip");
        let _ = tx.send("Baixando o pacote da NVIDIA (pode demorar)...".to_owned());
        if let Err(e) = curl(DLSS_URL, &zip) {
            let _ = tx.send(format!("Falhou: {e}"));
            return;
        }
        let result = extract_dlss(&zip, &dir, &tx);
        let _ = std::fs::remove_file(&zip);
        match result {
            Ok(()) => {
                let _ = tx.send("DLSS pronto; é usado na próxima vez que o jogo abrir.".to_owned());
            }
            Err(e) => {
                let _ = tx.send(format!("Falhou: {e}"));
            }
        }
    });
}

/// Takes the eight DLLs out of the Streamline zip, the 64-bit x64 ones only.
fn extract_dlss(zip: &Path, dir: &Path, tx: &Sender<String>) -> Result<(), String> {
    let file = std::fs::File::open(zip).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
    let mut got = 0;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        let path = entry.name().replace('\\', "/");
        let Some(name) = path.rsplit('/').next() else { continue };
        if !DLSS_FILES.contains(&name) {
            continue;
        }
        // Only the production copies: the zip also carries development
        // builds and per-feature artifacts of the same DLLs.
        if !path.eq_ignore_ascii_case(&format!("bin/x64/{name}")) {
            continue;
        }
        let to = dir.join(name);
        let mut out = std::fs::File::create(&to).map_err(|e| e.to_string())?;
        std::io::copy(&mut entry, &mut out).map_err(|e| e.to_string())?;
        got += 1;
        let _ = tx.send(format!("{name}: {:.1} MB ok", std::fs::metadata(&to).map_or(0, |m| m.len()) as f64 / 1_048_576.0));
    }
    if got == 0 {
        return Err("nenhuma DLL do DLSS no pacote".to_owned());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::FILES;

    #[test]
    fn every_file_is_named_and_hashed() {
        for (name, hash) in FILES {
            assert!(name.ends_with(".dll"), "{name}");
            assert_eq!(hash.len(), 64, "{name}");
            assert!(hash.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_lowercase()), "{name}");
        }
    }
}
