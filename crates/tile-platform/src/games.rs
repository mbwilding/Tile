//! Telling games from other programs, so `general.ignore_games` can leave them alone.

use std::{
    collections::HashMap,
    path::Path,
    time::{Duration, Instant},
};

use winsafe::{self as w, co};

use crate::windows::process_path;

/// Game stores and launchers, by program name in lower case. What they start is a game.
const LAUNCHERS: &[&str] = &[
    "steam.exe",
    "battle.net.exe",
    "galaxyclient.exe",
    "epicgameslauncher.exe",
    "eadesktop.exe",
    "origin.exe",
    "upc.exe",
    "ubisoftconnect.exe",
    "riotclientservices.exe",
    "amazon games.exe",
    "itch.exe",
    "playnite.desktopapp.exe",
    "playnite.fullscreenapp.exe",
    "heroic.exe",
];

/// The launchers' own helper programs (browser views, updaters, sign-in windows), by program name
/// in lower case. Like the launchers themselves, these are never games.
const HELPERS: &[&str] = &[
    "steamwebhelper.exe",
    "battle.net launcher.exe",
    "agent.exe",
    "epicwebhelper.exe",
    "unrealcefsubprocess.exe",
    "galaxyclient helper.exe",
    "ealauncher.exe",
    "eabackgroundservice.exe",
    "qtwebengineprocess.exe",
    "uplaywebcore.exe",
    "upc_launcher.exe",
    "riotclientux.exe",
    "riotclientuxrender.exe",
    "leagueclient.exe",
    "leagueclientux.exe",
    "leagueclientuxrender.exe",
    "cefsharp.browsersubprocess.exe",
];

/// Build folders a launcher's program may sit in, below the folder that holds all of its own
/// programs, like Epic's `Launcher\Portal\Binaries\Win64`.
const BUILD_FOLDERS: &[&str] = &[
    "bin", "binaries", "win64", "win32", "x64", "x86", "portal", "engine",
];

/// Folders, in lower case, that only stores install games into.
const LIBRARIES: &[&str] = &[
    r"\steamapps\common\",
    r"\gog games\",
    r"\xboxgames\",
    r"\ea games\",
];

/// Folders inside a launcher's own folder that hold its games rather than its own programs.
const LAUNCHER_LIBRARIES: &[&str] = &[r"\steamapps\", r"\games\"];

/// How long the stores' lists of installed games are trusted before being read again.
const STALE: Duration = Duration::from_secs(30);

/// How far up the process tree to look for a launcher.
const MAX_DEPTH: usize = 8;

/// What the stores and Windows say is installed, read on demand and kept for a while.
#[derive(Default)]
pub struct Games {
    /// Programs Windows has recognised as games, by full path in lower case.
    known: Vec<String>,
    /// Folders the stores installed games into, in lower case, ending in `\`.
    folders: Vec<String>,
    read_at: Option<Instant>,
    /// Answers already given, by process and path.
    seen: HashMap<(u32, String), bool>,
}

impl Games {
    /// Knows nothing yet; the lists are read on the first question.
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether the process `pid`, running the program at `path`, is a game.
    pub fn is_game(&mut self, pid: u32, path: &str) -> bool {
        if path.is_empty() {
            return false;
        }
        if self.read_at.is_none_or(|at| at.elapsed() > STALE) {
            self.known = windows_games();
            self.folders = epic_folders();
            self.folders.extend(gog_folders());
            self.read_at = Some(Instant::now());
            self.seen.clear();
        }
        let path = path.to_lowercase();
        if is_launcher(&path) {
            return false;
        }
        if let Some(&game) = self.seen.get(&(pid, path.clone())) {
            return game;
        }
        let game = in_library(&path)
            || self.known.contains(&path)
            || self.folders.iter().any(|f| path.starts_with(f.as_str()))
            || launched_by_store(pid, &path);
        if game {
            tracing::info!("{path} is a game");
        }
        self.seen.insert((pid, path), game);
        game
    }
}

/// Whether a lower case program path is a launcher or one of its helpers.
fn is_launcher(path: &str) -> bool {
    let name = path.rsplit(['\\', '/']).next().unwrap_or(path);
    LAUNCHERS.contains(&name) || HELPERS.contains(&name)
}

/// The folder holding a launcher's own programs, from its program's lower case path: its folder,
/// less any build folders it sits in.
fn launcher_root(launcher: &str) -> Option<String> {
    let mut dir = Path::new(launcher).parent()?;
    while let Some(name) = dir.file_name().and_then(|n| n.to_str())
        && BUILD_FOLDERS.contains(&name)
        && let Some(up) = dir.parent()
    {
        dir = up;
    }
    folder(&dir.to_string_lossy())
}

/// Whether a lower case path is in a folder only stores install games into.
fn in_library(path: &str) -> bool {
    LIBRARIES.iter().any(|l| path.contains(l))
}

/// Whether a lower case program path is a launcher's own (its UI, its browser helpers) rather
/// than one of its games, given the launcher's folder in lower case ending in `\`.
fn launcher_own(path: &str, launcher_dir: &str) -> bool {
    path.strip_prefix(launcher_dir)
        .is_some_and(|rest| !LAUNCHER_LIBRARIES.iter().any(|l| rest.contains(&l[1..])))
}

/// A folder as a lower case prefix ending in `\`.
fn folder(dir: &str) -> Option<String> {
    let dir = dir.trim().trim_end_matches(['\\', '/']).replace('/', "\\");
    (!dir.is_empty()).then(|| format!("{}\\", dir.to_lowercase()))
}

/// Whether a process was started, directly or through others, by a game store or launcher.
fn launched_by_store(pid: u32, path: &str) -> bool {
    let Ok(mut snapshot) = w::HPROCESSLIST::CreateToolhelp32Snapshot(co::TH32CS::SNAPPROCESS, None)
    else {
        return false;
    };
    let parents: HashMap<u32, (u32, String)> = snapshot
        .iter_processes()
        .filter_map(Result::ok)
        .map(|p| {
            (
                p.th32ProcessID,
                (p.th32ParentProcessID, p.szExeFile().to_lowercase()),
            )
        })
        .collect();
    let mut current = pid;
    for _ in 0..MAX_DEPTH {
        let Some(&(parent, _)) = parents.get(&current) else {
            return false;
        };
        let Some((_, name)) = parents.get(&parent) else {
            return false;
        };
        if parent == current || parent == 0 {
            return false;
        }
        if LAUNCHERS.contains(&name.as_str()) {
            // A launcher whose folder can't be read can't say what is its own: not a game.
            return launcher_root(&process_path(parent).to_lowercase())
                .is_some_and(|root| !launcher_own(path, &root));
        }
        current = parent;
    }
    false
}

/// The programs Windows has recognised as games (for Game Bar and Game Mode).
fn windows_games() -> Vec<String> {
    subkey_values(
        &w::HKEY::CURRENT_USER,
        r"System\GameConfigStore\Children",
        "MatchedExeFullPath",
    )
    .into_iter()
    .map(|p| p.to_lowercase())
    .collect()
}

/// The folders GOG Galaxy installed games into.
fn gog_folders() -> Vec<String> {
    subkey_values(
        &w::HKEY::LOCAL_MACHINE,
        r"SOFTWARE\WOW6432Node\GOG.com\Games",
        "path",
    )
    .iter()
    .filter_map(|d| folder(d))
    .collect()
}

/// The folders the Epic Games Launcher installed games into, from its manifests.
fn epic_folders() -> Vec<String> {
    let Some(data) = std::env::var_os("ProgramData") else {
        return Vec::new();
    };
    let dir = Path::new(&data).join(r"Epic\EpicGamesLauncher\Data\Manifests");
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .filter_map(Result::ok)
        .filter(|e| e.path().extension().is_some_and(|x| x == "item"))
        .filter_map(|e| std::fs::read_to_string(e.path()).ok())
        .filter_map(|text| epic_game_folder(&text))
        .collect()
}

/// The install folder of an Epic manifest, if it is a game's (not the engine's or a plugin's).
fn epic_game_folder(manifest: &str) -> Option<String> {
    let item: serde_json::Value = serde_json::from_str(manifest).ok()?;
    let game = item["AppCategories"]
        .as_array()?
        .iter()
        .any(|c| c.as_str() == Some("games"));
    game.then(|| folder(item["InstallLocation"].as_str()?))
        .flatten()
}

/// The `REG_SZ` value `name` of every subkey of `key`.
fn subkey_values(root: &w::HKEY, key: &str, name: &str) -> Vec<String> {
    let Ok(parent) = root.RegOpenKeyEx(Some(key), co::REG_OPTION::default(), co::KEY::READ) else {
        return Vec::new();
    };
    let Ok(children) = parent.RegEnumKeyEx() else {
        return Vec::new();
    };
    children
        .filter_map(Result::ok)
        .filter_map(|child| {
            match parent.RegGetValue(Some(&child), Some(name), co::RRF::RT_REG_SZ) {
                Ok(w::RegistryValue::Sz(text)) if !text.is_empty() => Some(text),
                _ => None,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_store_libraries() {
        assert!(in_library(
            r"d:\steamlibrary\steamapps\common\hades\hades.exe"
        ));
        assert!(in_library(r"c:\xboxgames\halo\content\halo.exe"));
        assert!(!in_library(r"c:\program files (x86)\steam\steam.exe"));
    }

    #[test]
    fn tells_a_launchers_own_programs_from_its_games() {
        let steam = r"c:\program files (x86)\steam\";
        assert!(launcher_own(
            r"c:\program files (x86)\steam\bin\cef\cef.win64\steamwebhelper.exe",
            steam
        ));
        assert!(!launcher_own(
            r"c:\program files (x86)\steam\steamapps\common\portal 2\portal2.exe",
            steam
        ));
        let ubisoft = r"c:\program files (x86)\ubisoft\ubisoft game launcher\";
        assert!(!launcher_own(
            r"c:\program files (x86)\ubisoft\ubisoft game launcher\games\anno\anno.exe",
            ubisoft
        ));
        assert!(!launcher_own(
            r"c:\program files (x86)\world of warcraft\_retail_\wow.exe",
            r"c:\program files (x86)\battle.net\"
        ));
    }

    #[test]
    fn launchers_and_their_helpers_are_never_games() {
        assert!(is_launcher(r"c:\program files (x86)\steam\steam.exe"));
        assert!(is_launcher(
            r"c:\program files\electronic arts\ea desktop\ea desktop\eadesktop.exe"
        ));
        assert!(is_launcher(
            r"c:\riot games\league of legends\leagueclient.exe"
        ));
        assert!(!is_launcher(
            r"c:\program files (x86)\world of warcraft\_retail_\wow.exe"
        ));
    }

    #[test]
    fn finds_a_launchers_root_past_its_build_folders() {
        let epic = launcher_root(
            r"c:\program files (x86)\epic games\launcher\portal\binaries\win64\epicgameslauncher.exe",
        )
        .unwrap();
        assert_eq!(epic, r"c:\program files (x86)\epic games\launcher\");
        assert!(launcher_own(
            r"c:\program files (x86)\epic games\launcher\engine\binaries\win64\epicwebhelper.exe",
            &epic
        ));
        assert_eq!(
            launcher_root(r"c:\program files (x86)\steam\steam.exe").as_deref(),
            Some(r"c:\program files (x86)\steam\")
        );
    }

    #[test]
    fn reads_epic_manifests() {
        let game = r#"{"InstallLocation": "D:/Epic Games/Fortnite/", "AppCategories": ["public", "games"]}"#;
        assert_eq!(
            epic_game_folder(game).as_deref(),
            Some(r"d:\epic games\fortnite\")
        );
        let engine =
            r#"{"InstallLocation": "C:\\Epic Games\\UE_5.4", "AppCategories": ["engines"]}"#;
        assert_eq!(epic_game_folder(engine), None);
    }

    #[test]
    fn makes_folder_prefixes() {
        assert_eq!(
            folder(r"C:\GOG Games\Witcher 3\").as_deref(),
            Some(r"c:\gog games\witcher 3\")
        );
        assert_eq!(folder("  "), None);
    }
}
