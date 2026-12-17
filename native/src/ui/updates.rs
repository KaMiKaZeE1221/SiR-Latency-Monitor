//! Update state for Settings > About: checks GitHub releases in the
//! background, downloads and verifies the installer, then runs it.

use super::App;
use crate::core::Tone;
use crate::updater;
use eframe::egui;
use serde_json::Value;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;

type Download = (Arc<AtomicU64>, Receiver<Result<PathBuf, String>>);

#[derive(Default)]
pub struct Updates {
    started: bool,
    /// The running check, and whether it was the silent startup check.
    checking: Option<(Receiver<Result<Value, String>>, bool)>,
    pub status: Option<Result<Value, String>>,
    download: Option<Download>,
    pub installer: Option<Result<PathBuf, String>>,
}

impl Updates {
    pub fn checking(&self) -> bool {
        self.checking.is_some()
    }

    pub fn downloading(&self) -> Option<u64> {
        self.download.as_ref().map(|(bytes, _)| bytes.load(Ordering::Relaxed))
    }

    pub fn available(&self) -> Option<&Value> {
        self.status.as_ref().and_then(|s| s.as_ref().ok()).filter(|s| s["updateAvailable"].as_bool() == Some(true))
    }

    pub fn release_url(&self) -> Option<String> {
        self.status.as_ref().and_then(|s| s.as_ref().ok()).and_then(|s| s["releaseUrl"].as_str()).map(String::from)
    }
}

impl App {
    /// Runs every frame: starts the startup check once and collects results.
    pub(super) fn receive_updates(&mut self, ctx: &egui::Context) {
        if !self.updates.started {
            self.updates.started = true;
            if self.s.auto_check_for_updates {
                self.start_update_check(ctx, true);
            }
        }
        if let Some((rx, silent)) = &self.updates.checking {
            if let Ok(result) = rx.try_recv() {
                let silent = *silent;
                self.updates.checking = None;
                if let Ok(status) = &result {
                    if status["updateAvailable"].as_bool() == Some(true) {
                        let version = status["latestVersion"].as_str().unwrap_or("?").to_string();
                        self.toast("Update available", format!("SiR Latency Monitor {version} is ready to install from Settings › About."), Tone::Info, ctx);
                    } else if !silent {
                        self.toast("You're up to date", format!("SiR Latency Monitor {} is the latest version.", env!("CARGO_PKG_VERSION")), Tone::Info, ctx);
                    }
                }
                // A failed startup check stays quiet; the About pane shows the error.
                self.updates.status = Some(result);
            }
        }
        if let Some((_, rx)) = &self.updates.download {
            if let Ok(result) = rx.try_recv() {
                self.updates.download = None;
                if let Err(error) = &result {
                    self.toast("Update failed", error.clone(), Tone::Danger, ctx);
                }
                self.updates.installer = Some(result);
            }
        }
    }

    pub(super) fn start_update_check(&mut self, ctx: &egui::Context, silent: bool) {
        if self.updates.checking.is_some() {
            return;
        }
        let (tx, rx) = channel();
        self.updates.checking = Some((rx, silent));
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(updater::check());
            ctx.request_repaint();
        });
    }

    pub(super) fn start_update_download(&mut self, ctx: &egui::Context) {
        let Some(status) = self.updates.available().cloned() else {
            return;
        };
        if self.updates.download.is_some() {
            return;
        }
        let progress = Arc::new(AtomicU64::new(0));
        let (tx, rx) = channel();
        self.updates.download = Some((progress.clone(), rx));
        self.updates.installer = None;
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(updater::download(&status, progress));
            ctx.request_repaint();
        });
    }

    /// Starts the verified installer and closes the app so it can replace the files.
    pub(super) fn install_update(&mut self, ctx: &egui::Context) {
        let Some(Ok(path)) = self.updates.installer.clone() else {
            return;
        };
        match updater::launch_installer(&path) {
            Ok(()) => self.quit(),
            Err(error) => self.toast("Update failed", error, Tone::Danger, ctx),
        }
    }
}
