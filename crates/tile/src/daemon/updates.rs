//! Checking for and installing new releases, as `general.update` says; see [`crate::update`].

use std::time::Duration;

use tile_config::UpdateMode;
use tokio::time::Instant;

use super::Daemon;
use crate::update::{self, Installed, Release};

/// How long after starting the first check waits, so it doesn't slow the start.
pub(super) const FIRST_CHECK: Duration = Duration::from_secs(30);
/// How often to check after that.
const CHECK_EVERY: Duration = Duration::from_secs(6 * 60 * 60);
/// The longest a check may take, on top of WinHTTP's own timeouts, before it counts as failed.
const CHECK_TIMEOUT: Duration = Duration::from_secs(45);
/// The longest downloading the new program may take.
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(5 * 60);

/// What a check or an install running off the daemon's thread found.
pub(super) enum UpdateMsg {
    /// A check finished.
    Checked(Result<Option<Release>, String>),
    /// The update is in place.
    Installed(Installed),
    /// Downloading or installing failed.
    Failed(String),
}

/// Where updating stands.
#[derive(Default)]
pub(super) struct Updates {
    /// When to check next, unless `general.update` is `off` or this isn't the installed Tile.
    pub(super) check_at: Option<Instant>,
    /// The newer release the last check found.
    found: Option<Release>,
    checking: bool,
    /// `update` asked for the newest release, which the check running now finds.
    wanted: bool,
    installing: bool,
}

impl Daemon {
    fn update_mode(&self) -> UpdateMode {
        self.loaded.config.general.update
    }

    /// Checks again after `delay`, or never while `general.update` is `off`.
    pub(super) fn schedule_update_check(&mut self, delay: Duration) {
        self.updates.check_at = (self.update_mode() != UpdateMode::Off && update::installed())
            .then(|| Instant::now() + delay);
    }

    /// Asks GitHub for a newer release off the daemon's thread, unless a check is running.
    pub(super) fn check_for_update(&mut self) {
        self.schedule_update_check(CHECK_EVERY);
        if self.updates.checking {
            return;
        }
        self.updates.checking = true;
        let tx = self.update_tx.clone();
        tokio::spawn(async move {
            let result = match tokio::time::timeout(
                CHECK_TIMEOUT,
                tokio::task::spawn_blocking(update::check),
            )
            .await
            {
                Ok(Ok(Ok(found))) => Ok(found),
                Ok(Ok(Err(e))) => Err(format!("{e:#}")),
                Ok(Err(e)) => Err(e.to_string()),
                Err(_) => Err("GitHub didn't answer in time".to_owned()),
            };
            let _ = tx.send(UpdateMsg::Checked(result));
        });
    }

    pub(super) fn on_update(&mut self, msg: UpdateMsg) {
        match msg {
            UpdateMsg::Checked(result) => {
                self.updates.checking = false;
                let wanted = std::mem::take(&mut self.updates.wanted);
                match result {
                    Ok(Some(release)) => {
                        tracing::info!("Tile {} is available", release.version);
                        self.updates.found = Some(release);
                        self.show_update();
                        if wanted || self.update_mode() == UpdateMode::Auto {
                            self.install_found();
                        }
                    }
                    Ok(None) => {
                        self.updates.found = None;
                        self.show_update();
                        if wanted {
                            tracing::info!("Tile {} is the latest release", update::current());
                        }
                    }
                    Err(e) => {
                        tracing::warn!("couldn't check for updates: {e}");
                        self.show_update();
                    }
                }
            }
            UpdateMsg::Installed(Installed::Restart) => {
                tracing::info!("updated; restarting");
                self.quit = true;
            }
            UpdateMsg::Installed(Installed::Handed) => {
                tracing::info!("the new version's installer is taking over");
            }
            UpdateMsg::Failed(e) => {
                tracing::warn!("couldn't update: {e}");
                self.updates.installing = false;
                self.show_update();
            }
        }
    }

    /// `update`: asks GitHub for the newest release now and installs it, so a release that came
    /// out since the last check isn't skipped.
    pub(super) fn install_update(&mut self) {
        if self.updates.installing {
            return;
        }
        if !update::installed() {
            tracing::warn!(
                "only an installed Tile updates itself; this one runs from {}",
                std::env::current_exe()
                    .map(|p| p.display().to_string())
                    .unwrap_or_default()
            );
            return;
        }
        self.updates.wanted = true;
        self.show_update();
        self.check_for_update();
    }

    /// Downloads and installs the release the last check found.
    fn install_found(&mut self) {
        let Some(release) = self.updates.found.clone() else {
            return;
        };
        if self.updates.installing {
            return;
        }
        tracing::info!("updating to {}", release.version);
        self.updates.installing = true;
        self.show_update();
        let tx = self.update_tx.clone();
        tokio::spawn(async move {
            let download = tokio::task::spawn_blocking(move || update::download(&release));
            let msg = match tokio::time::timeout(DOWNLOAD_TIMEOUT, download).await {
                Ok(Ok(Ok(dir))) => match update::install(&dir).await {
                    Ok(installed) => UpdateMsg::Installed(installed),
                    Err(e) => UpdateMsg::Failed(format!("{e:#}")),
                },
                Ok(Ok(Err(e))) => UpdateMsg::Failed(format!("{e:#}")),
                Ok(Err(e)) => UpdateMsg::Failed(e.to_string()),
                Err(_) => UpdateMsg::Failed("the download took too long".to_owned()),
            };
            let _ = tx.send(msg);
        });
    }

    /// Shows the release on offer in the tray menu and the launcher, greyed out in the tray and
    /// gone from the launcher from the click until the update ends or fails, so it can't be
    /// started twice.
    fn show_update(&self) {
        let busy = self.updates.wanted || self.updates.installing;
        let version = self.updates.found.as_ref().map(|r| r.version.as_str());
        self.tray.set_update(version, busy);
        self.launcher
            .set_update(version.filter(|_| !busy).map(str::to_owned));
    }
}
