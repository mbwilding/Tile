//! Updating an installed Tile from its GitHub releases: [`check`] finds a newer release,
//! [`download`] fetches and verifies its `Tile.exe`, and [`install`] puts it in place and
//! restarts Tile and the launcher on it.
//!
//! An elevated Tile (the usual one, started by the sign-in task) copies the new program into
//! `C:\Program Files\Tile` itself, with no UAC prompt. Otherwise the new program's own
//! `tile install` does it, which asks for admin rights.

use std::{
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    time::Duration,
};

use anyhow::{Context, bail};
use serde::Deserialize;
use tile_ipc::launcher::{self, LaunchRequest};
use tile_platform::{EXE, install_dir};

/// The newest release, from GitHub's API.
const LATEST_URL: &str = "https://api.github.com/repos/mbwilding/Tile/releases/latest";
/// GitHub's API refuses requests without a user agent.
const USER_AGENT: &str = "Tile-updater";
/// How long the old launcher gets to exit before the new one starts.
const LAUNCHER_HANDOVER_SECS: u32 = 2;

/// A release newer than the one running.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    /// Its version, like `0.1.64`.
    pub version: String,
    url: String,
    /// The SHA-256 GitHub lists for `Tile.exe`, in lower-case hex, if it lists one.
    sha256: Option<String>,
}

#[derive(Deserialize)]
struct ApiRelease {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<ApiAsset>,
}

#[derive(Deserialize)]
struct ApiAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    digest: Option<String>,
}

/// The version running.
pub fn current() -> &'static str {
    env!("TILE_VERSION")
}

/// `1.2.3` (or `v1.2.3`) as numbers.
fn parse(version: &str) -> Option<(u64, u64, u64)> {
    let mut parts = version.trim().trim_start_matches('v').split('.');
    let mut next = || parts.next()?.parse().ok();
    let parsed = (next()?, next()?, next()?);
    parts.next().is_none().then_some(parsed)
}

/// Whether `candidate` is a later version than `current`.
fn is_newer(candidate: &str, current: &str) -> bool {
    matches!((parse(candidate), parse(current)), (Some(c), Some(r)) if c > r)
}

/// The release in GitHub's `json`, if it is newer than `current` and has a `Tile.exe`.
fn newer_release(json: &[u8], current: &str) -> anyhow::Result<Option<Release>> {
    let release: ApiRelease = serde_json::from_slice(json).context("unexpected reply")?;
    if release.draft || release.prerelease || !is_newer(&release.tag_name, current) {
        return Ok(None);
    }
    Ok(release
        .assets
        .into_iter()
        .find(|a| a.name.eq_ignore_ascii_case(EXE))
        .map(|asset| Release {
            version: release.tag_name.trim_start_matches('v').to_owned(),
            url: asset.browser_download_url,
            sha256: asset
                .digest
                .and_then(|d| d.strip_prefix("sha256:").map(str::to_lowercase)),
        }))
}

/// Whether this is the installed Tile, the only one that updates itself.
pub fn installed() -> bool {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
        .is_some_and(|dir| {
            dir.to_string_lossy()
                .eq_ignore_ascii_case(&install_dir().to_string_lossy())
        })
}

/// Asks GitHub for the newest release, and returns it if it is newer than this one. Blocks.
pub fn check() -> anyhow::Result<Option<Release>> {
    let json = tile_sys::http::get(
        LATEST_URL,
        USER_AGENT,
        &["Accept: application/vnd.github+json"],
    )
    .context("couldn't reach GitHub")?;
    newer_release(&json, current())
}

/// Downloads `release`'s `Tile.exe` into a folder of its own under the temp folder, checks it
/// against GitHub's digest, and returns the folder. Blocks.
pub fn download(release: &Release) -> anyhow::Result<PathBuf> {
    let body = tile_sys::http::get(&release.url, USER_AGENT, &[])
        .with_context(|| format!("couldn't download {}", release.version))?;
    if let Some(expected) = &release.sha256 {
        let actual = tile_sys::http::sha256_hex(&body)?;
        if &actual != expected {
            bail!("the download of {} is corrupt", release.version);
        }
    }
    let dir = std::env::temp_dir().join(format!("Tile-update-{}", release.version));
    std::fs::create_dir_all(&dir).with_context(|| format!("couldn't create {}", dir.display()))?;
    std::fs::write(dir.join(EXE), &body)
        .with_context(|| format!("couldn't save the download to {}", dir.display()))?;
    Ok(dir)
}

/// What [`install`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Installed {
    /// The new program is in place and starts once this Tile exits, which it should now.
    Restart,
    /// The new program's `tile install` took over; it stops this Tile itself.
    Handed,
}

/// Installs the `Tile.exe` downloaded into `dir`. See [`Installed`] for what the caller does
/// next.
pub async fn install(dir: &Path) -> anyhow::Result<Installed> {
    let new = dir.join(EXE);
    if !tile_platform::is_elevated() {
        tile_sys::spawn_detached(&new, &["install"][..]).context("couldn't start the installer")?;
        return Ok(Installed::Handed);
    }
    crate::install::copy_programs(dir, &install_dir())?;
    let installed = install_dir().join(EXE);
    restart_launcher(&installed).await;
    let pid = std::process::id().to_string();
    tile_sys::spawn_detached(&installed, &["--restart-after", pid.as_str()][..])
        .context("couldn't schedule the restart")?;
    Ok(Installed::Restart)
}

/// Has the running launcher start the new one as the normal user, then exit so the new one can
/// take over its pipe.
async fn restart_launcher(installed: &Path) {
    if !launcher::is_running().await {
        return;
    }
    let start = tile_platform::headless_command(installed, "--launcher");
    let request = LaunchRequest::Exec {
        // Not `start /B`: a headless conhost sharing cmd's null handles exits at once.
        command_line: format!(
            "ping -n {} 127.0.0.1 >nul & start \"\" {start}",
            LAUNCHER_HANDOVER_SECS + 1
        ),
        hidden: true,
    };
    if let Err(e) = launcher::send(&request).await {
        tracing::warn!("couldn't restart the launcher: {e}");
        return;
    }
    if let Err(e) = launcher::send(&LaunchRequest::Exit).await {
        tracing::warn!("couldn't stop the old launcher: {e}");
    }
}

/// `--restart-after <pid>`: waits for the Tile with that process id to exit, then starts this
/// program in its place, with no console window.
pub fn restart_after(pid: u32) {
    tracing::info!("waiting for Tile {pid} to exit before restarting");
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    // Fails at once when the process has already gone.
    let _ = tile_platform::wait_for_exit(pid);
    while std::time::Instant::now() < deadline {
        if tile_sys::single_instance("Tile").is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let Ok(exe) = std::env::current_exe() else {
        tracing::error!("couldn't find this program to restart Tile after updating");
        return;
    };
    // A headless conhost given null standard handles, as `spawn_detached` does, exits at once
    // without starting Tile, so `start` gives it its own.
    let start = tile_platform::headless_command(&exe, "");
    let result = tile_sys::hide_console(
        std::process::Command::new("cmd").raw_arg(format!("/C start \"\" {start}")),
    )
    .spawn();
    match result {
        Ok(_) => tracing::info!("restarted Tile {} after updating", current()),
        Err(e) => tracing::error!("couldn't restart Tile after updating: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_versions_by_number() {
        assert!(is_newer("0.1.10", "0.1.9"));
        assert!(is_newer("v1.0.0", "0.9.99"));
        assert!(!is_newer("0.1.9", "0.1.9"));
        assert!(!is_newer("0.1.8", "0.1.9"));
        assert!(!is_newer("0.1", "0.0.1"));
        assert!(!is_newer("0.2.0-beta", "0.1.0"));
    }

    fn json(tag: &str, prerelease: bool) -> String {
        format!(
            r#"{{"tag_name":"{tag}","prerelease":{prerelease},"assets":[
                {{"name":"Tile-Setup-{tag}.exe","browser_download_url":"https://x/setup"}},
                {{"name":"Tile.exe","browser_download_url":"https://x/Tile.exe",
                  "digest":"sha256:ABCDEF"}}]}}"#
        )
    }

    #[test]
    fn picks_the_program_from_a_newer_release() {
        let release = newer_release(json("0.1.70", false).as_bytes(), "0.1.64")
            .unwrap()
            .unwrap();
        assert_eq!(release.version, "0.1.70");
        assert_eq!(release.url, "https://x/Tile.exe");
        assert_eq!(release.sha256.as_deref(), Some("abcdef"));
    }

    #[test]
    fn ignores_older_and_pre_releases() {
        assert_eq!(
            newer_release(json("0.1.60", false).as_bytes(), "0.1.64").unwrap(),
            None
        );
        assert_eq!(
            newer_release(json("0.1.70", true).as_bytes(), "0.1.64").unwrap(),
            None
        );
        assert!(newer_release(b"not json", "0.1.64").is_err());
    }

    /// Talks to GitHub: `cargo test -p tile -- --ignored downloads_the_latest_release`.
    #[test]
    #[ignore = "needs the network"]
    fn downloads_the_latest_release() {
        let release = check()
            .unwrap()
            .expect("a checkout's 0.1.0 is older than any release");
        assert!(release.sha256.is_some());
        let dir = download(&release).unwrap();
        assert!(std::fs::metadata(dir.join(EXE)).unwrap().len() > 1_000_000);
        let _ = std::fs::remove_dir_all(dir);
    }
}
