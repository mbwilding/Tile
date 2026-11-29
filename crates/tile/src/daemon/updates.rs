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

/// What a check or an install running off the daemon's thread found.
pub(super) enum UpdateMsg {
    /// A check finished; `install` when it was asked for by `update`, which installs what it
    /// finds.
    Checked {
        result: Result<Option<Release>, String>,
        install: bool,
    },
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
    /// The newer release found.
    found: Option<Release>,
    checking: bool,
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

    /// Asks GitHub for a newer release off the daemon's thread, installing it with `install`.
    pub(super) fn check_for_update(&mut self, install: bool) {
        self.schedule_update_check(CHECK_EVERY);
        if self.updates.checking {
            return;
        }
        self.updates.checking = true;
        let tx = self.update_tx.clone();
        tokio::spawn(async move {
            let result = tokio::task::spawn_blocking(update::check)
                .await
                .map_err(|e| e.to_string())
                .and_then(|r| r.map_err(|e| format!("{e:#}")));
            let _ = tx.send(UpdateMsg::Checked { result, install });
        });
    }

    pub(super) fn on_update(&mut self, msg: UpdateMsg) {
        match msg {
            UpdateMsg::Checked { result, install } => {
                self.updates.checking = false;
                match result {
                    Ok(Some(release)) => {
                        tracing::info!("Tile {} is available", release.version);
                        self.updates.found = Some(release);
                        self.show_update();
                        if install || self.update_mode() == UpdateMode::Auto {
                            self.install_update();
                        }
                    }
                    Ok(None) => {
                        if install {
                            tracing::info!("Tile {} is the latest release", update::current());
                        }
                    }
                    Err(e) => tracing::warn!("couldn't check for updates: {e}"),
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

    /// `update`: installs the newer release, checking for one first if none is known yet.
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
        let Some(release) = self.updates.found.clone() else {
            self.check_for_update(true);
            return;
        };
        tracing::info!("updating to {}", release.version);
        self.updates.installing = true;
        self.show_update();
        let tx = self.update_tx.clone();
        tokio::spawn(async move {
            let msg = match tokio::task::spawn_blocking(move || update::download(&release)).await {
                Ok(Ok(dir)) => match update::install(&dir).await {
                    Ok(installed) => UpdateMsg::Installed(installed),
                    Err(e) => UpdateMsg::Failed(format!("{e:#}")),
                },
                Ok(Err(e)) => UpdateMsg::Failed(format!("{e:#}")),
                Err(e) => UpdateMsg::Failed(e.to_string()),
            };
            let _ = tx.send(msg);
        });
    }

    /// Shows the release on offer in the tray menu and the launcher.
    fn show_update(&self) {
        let version = self.updates.found.as_ref().map(|r| r.version.as_str());
        self.tray.set_update(version, self.updates.installing);
        self.launcher.set_update(
            version
                .filter(|_| !self.updates.installing)
                .map(str::to_owned),
        );
    }
}
