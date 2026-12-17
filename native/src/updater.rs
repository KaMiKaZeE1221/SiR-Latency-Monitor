//! In-app updates from GitHub releases, the same way SiR System Monitor does it:
//! `latest.yml` on the newest release names the installer, its size and its
//! SHA-512 (electron-builder's format). The installer is downloaded to %TEMP%,
//! checked against that hash, and then run.

use std::{
    fs::File,
    io::{Read, Write},
    path::PathBuf,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
};

use serde_json::{json, Value};
use sha2::{Digest, Sha512};

pub const REPOSITORY: &str = "KaMiKaZeE1221/SiR-Latency-Monitor";
const USER_AGENT: &str = concat!("SiR-Latency-Monitor/", env!("CARGO_PKG_VERSION"));

/// The fields of `latest.yml` the updater needs.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LatestYml {
    pub version: String,
    pub path: String,
    pub sha512: String,
    pub size: u64,
    pub release_date: String,
}

/// Reads `latest.yml`. Only the flat keys and the first `files` entry are used.
pub fn parse_latest_yml(text: &str) -> Option<LatestYml> {
    let mut latest = LatestYml::default();
    let mut file_url = String::new();
    let mut file_sha = String::new();
    for line in text.lines() {
        let nested = line.starts_with(' ') || line.starts_with('-');
        let trimmed = line.trim().trim_start_matches("- ").trim();
        let Some((key, value)) = trimmed.split_once(':') else {
            continue;
        };
        let value = value.trim().trim_matches(['\'', '"']).to_owned();
        match (nested, key.trim()) {
            (false, "version") => latest.version = value,
            (false, "path") => latest.path = value,
            (false, "sha512") => latest.sha512 = value,
            (false, "releaseDate") => latest.release_date = value,
            (true, "url") if file_url.is_empty() => file_url = value,
            (true, "sha512") if file_sha.is_empty() => file_sha = value,
            (true, "size") if latest.size == 0 => latest.size = value.parse().unwrap_or(0),
            _ => {}
        }
    }
    if latest.path.is_empty() {
        latest.path = file_url;
    }
    if latest.sha512.is_empty() {
        latest.sha512 = file_sha;
    }
    (!latest.version.is_empty() && !latest.path.is_empty() && !latest.sha512.is_empty()).then_some(latest)
}

/// True when `latest` is newer than `current`; a pre-release sorts before its release.
pub fn is_newer(current: &str, latest: &str) -> bool {
    let parse = |text: &str| semver::Version::parse(text.trim().trim_start_matches(['v', 'V'])).ok();
    match (parse(current), parse(latest)) {
        (Some(current), Some(latest)) => latest > current,
        _ => false,
    }
}

fn release_url(path: &str) -> String {
    format!("https://github.com/{REPOSITORY}/releases/latest/download/{path}")
}

/// Checks the newest GitHub release.
pub fn check() -> Result<Value, String> {
    let current = env!("CARGO_PKG_VERSION");
    let release_page = format!("https://github.com/{REPOSITORY}/releases/latest");
    let response = ureq::get(&release_url("latest.yml")).set("User-Agent", USER_AGENT).call();
    let text = match response {
        Ok(response) => response.into_string().map_err(|error| format!("Update check failed: {error}"))?,
        Err(ureq::Error::Status(404, _)) => {
            return Err("The latest release has no latest.yml, so it can't be installed from here. Use Open release page.".into());
        }
        Err(error) => return Err(format!("Update check failed: {error}")),
    };
    let latest = parse_latest_yml(&text).ok_or("The latest release's latest.yml could not be read.")?;
    // Release notes are optional; the API can be rate limited.
    let release = ureq::get(&format!("https://api.github.com/repos/{REPOSITORY}/releases/latest"))
        .set("User-Agent", USER_AGENT)
        .set("Accept", "application/vnd.github+json")
        .call()
        .ok()
        .and_then(|response| response.into_json::<Value>().ok())
        .unwrap_or(Value::Null);
    Ok(json!({
        "ok": true,
        "currentVersion": current,
        "latestVersion": latest.version,
        "updateAvailable": is_newer(current, &latest.version),
        "installerName": latest.path,
        "installerUrl": release_url(&latest.path),
        "sha512": latest.sha512,
        "size": latest.size,
        "releaseDate": latest.release_date,
        "releaseUrl": release.get("html_url").and_then(Value::as_str).unwrap_or(&release_page),
        "releaseTitle": release.get("name").and_then(Value::as_str).unwrap_or(""),
        "releaseNotes": release.get("body").and_then(Value::as_str).unwrap_or(""),
    }))
}

/// Downloads the installer named by a successful [`check`] and verifies its
/// SHA-512. `progress` receives the bytes written so far.
pub fn download(status: &Value, progress: Arc<AtomicU64>) -> Result<PathBuf, String> {
    let name = status["installerName"].as_str().unwrap_or_default();
    let url = status["installerUrl"].as_str().unwrap_or_default();
    let expected = status["sha512"].as_str().unwrap_or_default();
    let size = status["size"].as_u64().unwrap_or(0);
    // Only a plain installer file name is accepted, never a path.
    if name.is_empty() || name.contains(['/', '\\', ':']) || !name.to_ascii_lowercase().ends_with(".exe") {
        return Err("The release names an invalid installer file.".into());
    }
    let directory = std::env::temp_dir().join("SiR-Latency-Monitor-Update");
    std::fs::create_dir_all(&directory).map_err(|error| format!("Couldn't create the download folder: {error}"))?;
    let target = directory.join(name);
    let partial = directory.join(format!("{name}.part"));
    let response = ureq::get(url).set("User-Agent", USER_AGENT).call().map_err(|error| format!("Download failed: {error}"))?;
    let mut reader = response.into_reader();
    let mut file = File::create(&partial).map_err(|error| format!("Couldn't save the installer: {error}"))?;
    let mut hasher = Sha512::new();
    let mut buffer = vec![0u8; 256 * 1024];
    let mut written = 0u64;
    loop {
        let read = reader.read(&mut buffer).map_err(|error| format!("Download failed: {error}"))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        file.write_all(&buffer[..read]).map_err(|error| format!("Couldn't save the installer: {error}"))?;
        written += read as u64;
        progress.store(written, Ordering::Relaxed);
    }
    drop(file);
    let actual = base64(&hasher.finalize());
    if (size > 0 && written != size) || actual != expected {
        let _ = std::fs::remove_file(&partial);
        return Err("The downloaded installer didn't match the release's checksum, so it was deleted.".into());
    }
    let _ = std::fs::remove_file(&target);
    std::fs::rename(&partial, &target).map_err(|error| format!("Couldn't save the installer: {error}"))?;
    Ok(target)
}

/// Starts the downloaded installer.
#[cfg(windows)]
pub fn launch_installer(path: &std::path::Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
    let wide = |text: &std::ffi::OsStr| text.encode_wide().chain(Some(0)).collect::<Vec<u16>>();
    let verb = wide("open".as_ref());
    let file = wide(path.as_os_str());
    let result = unsafe { ShellExecuteW(std::ptr::null_mut(), verb.as_ptr(), file.as_ptr(), std::ptr::null(), std::ptr::null(), SW_SHOWNORMAL) };
    if result as isize > 32 {
        Ok(())
    } else {
        Err(format!("Windows couldn't start the installer (code {}).", result as isize))
    }
}

#[cfg(not(windows))]
pub fn launch_installer(_path: &std::path::Path) -> Result<(), String> {
    Err("Updates can only be installed on Windows.".into())
}

/// Standard base64 with padding (what electron-builder writes for `sha512`).
pub fn base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        out.push(TABLE[(n >> 18) as usize & 63] as char);
        out.push(TABLE[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 { TABLE[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if chunk.len() > 2 { TABLE[n as usize & 63] as char } else { '=' });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_latest_yml() {
        let text = "version: 1.3.0\nfiles:\n  - url: NetPulse-Setup-1.3.0.exe\n    sha512: abc==\n    size: 3500000\npath: NetPulse-Setup-1.3.0.exe\nsha512: abc==\nreleaseDate: '2026-12-17T10:20:34.472Z'\n";
        let latest = parse_latest_yml(text).unwrap();
        assert_eq!(latest.version, "1.3.0");
        assert_eq!(latest.path, "NetPulse-Setup-1.3.0.exe");
        assert_eq!(latest.sha512, "abc==");
        assert_eq!(latest.size, 3_500_000);
        assert_eq!(latest.release_date, "2026-12-17T10:20:34.472Z");
    }

    #[test]
    fn compares_versions() {
        assert!(is_newer("1.2.6", "1.3.0"));
        assert!(is_newer("1.3.0-beta.1", "1.3.0"));
        assert!(!is_newer("1.3.0", "1.2.6"));
        assert!(!is_newer("1.3.0", "v1.3.0"));
    }

    #[test]
    fn hashes_like_electron_builder() {
        assert_eq!(
            base64(&Sha512::digest(b"abc")),
            "3a81oZNherrMQXNJriBBMRLm+k6JqX6iCp7u5ktV05ohkpkqJ0/BqDa6PCOj/uu9RU1EI2Q86A4qmslPpUyknw=="
        );
    }

    /// Live check against the real GitHub release: `cargo test live_release -- --ignored`.
    #[test]
    #[ignore]
    fn live_release() {
        let status = check().unwrap();
        println!("{status}");
        let path = download(&status, Arc::new(AtomicU64::new(0))).unwrap();
        println!("verified {}", path.display());
        let _ = std::fs::remove_file(path);
    }
}
