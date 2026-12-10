//! Detecting the Hytale installation and the official Hytale Launcher.
//!
//! The launcher never installs or authenticates Hytale itself: the Hytale EULA (§5.1) requires
//! that the game is installed and authenticated through the official Hytale Launcher. We only
//! *read* the install: to show its state, and to find the `UserData` folder the game is given.
//!
//! Layout (Windows, the same relative layout is used on other platforms):
//! ```text
//! %APPDATA%\Hytale\
//!   patchline.json                     {"patchline":"release","user_data":"...\\UserData"}
//!   install\<patchline>\package\game\latest\Client\HytaleClient.exe
//!   install\<patchline>\package\game\latest\Server\HytaleServer.jar
//!   install\<patchline>\package\jre\latest\
//!   UserData\                          Mods\, Saves\, ... (default user data)
//! ```

use std::fs;
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::{Map, Value};

use crate::error::{Error, Result};
use crate::fsutil::read_json;

pub const PATCHLINE_FILE: &str = "patchline.json";
pub const DEFAULT_PATCHLINE: &str = "release";
pub const DEFAULT_USER_DATA_DIR: &str = "UserData";

/// The Hytale data folder (`%APPDATA%\Hytale` on Windows).
pub fn default_data_dir() -> Option<PathBuf> {
    #[cfg(target_os = "linux")]
    {
        if let Some(home) = dirs::home_dir() {
            let flatpak = home.join(".var/app/com.hypixel.HytaleLauncher/data/Hytale");
            if flatpak.exists() {
                return Some(flatpak);
            }
        }
    }
    dirs::data_dir().map(|d| d.join("Hytale"))
}

/// Locate the official Hytale Launcher executable.
pub fn default_launcher_path() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        if let Some(local) = dirs::data_local_dir() {
            let p = local.join("Programs").join("Hypixel Studios").join("Hytale Launcher").join("hytale-launcher.exe");
            if p.is_file() {
                return Some(p);
            }
        }
        if let Some(p) = registry_launcher_path()
            && p.is_file()
        {
            return Some(p);
        }
        None
    }
    #[cfg(target_os = "macos")]
    {
        let mut candidates = vec![PathBuf::from("/Applications/Hytale Launcher.app")];
        if let Some(home) = dirs::home_dir() {
            candidates.push(home.join("Applications/Hytale Launcher.app"));
        }
        candidates.into_iter().find(|p| p.exists())
    }
    #[cfg(all(not(windows), not(target_os = "macos")))]
    {
        // TODO(linux): the official launcher ships as a Flatpak (`flatpak run com.hypixel.HytaleLauncher`).
        None
    }
}

/// Read the install location from the launcher's uninstall entry (`DisplayIcon`).
#[cfg(windows)]
fn registry_launcher_path() -> Option<PathBuf> {
    use winreg::RegKey;
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};

    for hive in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        let Ok(uninstall) = RegKey::predef(hive).open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Uninstall")
        else {
            continue;
        };
        for name in uninstall.enum_keys().flatten() {
            let Ok(key) = uninstall.open_subkey(&name) else { continue };
            let display: String = key.get_value("DisplayName").unwrap_or_default();
            if !display.eq_ignore_ascii_case("Hytale Launcher") {
                continue;
            }
            let icon: String = key.get_value("DisplayIcon").unwrap_or_default();
            // DisplayIcon may look like `"C:\path\app.exe",0`.
            let icon = icon.split(',').next().unwrap_or("").trim().trim_matches('"');
            if !icon.is_empty() {
                return Some(PathBuf::from(icon));
            }
        }
    }
    None
}

/// The official launcher's `patchline.json`: the patchline it plays and the UserData folder it
/// gives the game. Read only: the official launcher owns this file and rewrites it on start.
#[derive(Debug, Clone)]
pub struct PatchlineFile {
    pub path: PathBuf,
    data: Map<String, Value>,
}

impl PatchlineFile {
    pub fn path_in(data_dir: &Path) -> PathBuf {
        data_dir.join(PATCHLINE_FILE)
    }

    pub fn read(data_dir: &Path) -> Result<Option<Self>> {
        Self::read_at(&Self::path_in(data_dir))
    }

    pub fn read_at(path: &Path) -> Result<Option<Self>> {
        if !path.is_file() {
            return Ok(None);
        }
        match read_json::<Value>(path)? {
            Value::Object(data) => Ok(Some(Self { path: path.to_path_buf(), data })),
            _ => Err(Error::other(format!("{} is not a JSON object", path.display()))),
        }
    }

    pub fn patchline(&self) -> &str {
        self.data.get("patchline").and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or(DEFAULT_PATCHLINE)
    }

    pub fn user_data(&self) -> Option<PathBuf> {
        self.data.get("user_data").and_then(Value::as_str).filter(|s| !s.is_empty()).map(PathBuf::from)
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameInstall {
    pub patchline: String,
    pub game_dir: PathBuf,
    pub client_path: PathBuf,
    pub server_jar: Option<PathBuf>,
    pub version: Option<String>,
}

/// Find the installed game for a patchline, if any.
pub fn find_game(data_dir: &Path, patchline: &str) -> Option<GameInstall> {
    let game_dir = data_dir.join("install").join(patchline).join("package").join("game").join("latest");
    let client_path =
        ["Client/HytaleClient.exe", "Client/HytaleClient", "Client/Hytale.app", "Client/HytaleClient.app"]
            .iter()
            .map(|c| game_dir.join(c))
            .find(|p| p.exists())?;
    let server_jar = Some(game_dir.join("Server").join("HytaleServer.jar")).filter(|p| p.is_file());
    let version = read_game_version(&game_dir, server_jar.as_deref());
    Some(GameInstall { patchline: patchline.to_string(), game_dir, client_path, server_jar, version })
}

/// Every patchline with an installed client.
pub fn installed_patchlines(data_dir: &Path) -> Vec<String> {
    let mut out: Vec<String> = fs::read_dir(data_dir.join("install"))
        .map(|rd| {
            rd.flatten()
                .filter(|e| e.path().is_dir())
                .filter_map(|e| e.file_name().into_string().ok())
                .filter(|name| find_game(data_dir, name).is_some())
                .collect()
        })
        .unwrap_or_default();
    out.sort();
    out
}

/// Best-effort game version. TODO: confirm where the official build stores its version string.
fn read_game_version(game_dir: &Path, server_jar: Option<&Path>) -> Option<String> {
    for name in [".version", "version.txt", "version"] {
        if let Ok(s) = fs::read_to_string(game_dir.join(name)) {
            let s = s.trim();
            if !s.is_empty() && s.len() <= 64 && !s.contains('\n') {
                return Some(s.to_string());
            }
        }
    }
    server_jar.and_then(jar_manifest_version)
}

/// `Implementation-Version` from a jar's `META-INF/MANIFEST.MF`.
fn jar_manifest_version(jar: &Path) -> Option<String> {
    let file = fs::File::open(jar).ok()?;
    let mut zip = zip::ZipArchive::new(BufReader::new(file)).ok()?;
    let mut entry = zip.by_name("META-INF/MANIFEST.MF").ok()?;
    if entry.size() > 256 * 1024 {
        return None;
    }
    let mut text = String::new();
    entry.read_to_string(&mut text).ok()?;
    text.lines()
        .find_map(|l| l.strip_prefix("Implementation-Version:"))
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

#[derive(Debug, Clone, Copy, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProcessStatus {
    /// The official Hytale Launcher is running.
    pub launcher_running: bool,
    /// The Hytale client is running.
    pub game_running: bool,
}

/// Check whether the official launcher and/or the game client are running.
pub fn process_status() -> ProcessStatus {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};

    let Ok(mut sys) = System::new() else {
        tracing::warn!("process list unavailable");
        return ProcessStatus::default();
    };
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
    let mut status = ProcessStatus::default();
    for process in sys.processes().values() {
        match process_name(process.name()).as_str() {
            "hytale-launcher" | "hytale launcher" | "hytalelauncher" => status.launcher_running = true,
            GAME_PROCESS => status.game_running = true,
            _ => {}
        }
    }
    status
}

/// The game client's process name, as [`process_name`] gives it.
const GAME_PROCESS: &str = "hytaleclient";

/// A process's executable name in lower case, without ".exe".
fn process_name(name: &std::ffi::OsStr) -> String {
    let name = name.to_string_lossy().to_ascii_lowercase();
    name.strip_suffix(".exe").map(str::to_string).unwrap_or(name)
}

/// The game client's process id, if it is running.
pub fn game_pid() -> Option<u32> {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};

    let Ok(mut sys) = System::new() else { return None };
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
    sys.processes().iter().find(|(_, p)| process_name(p.name()) == GAME_PROCESS).map(|(pid, _)| pid.as_u32())
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HytaleEnvironment {
    pub data_dir: PathBuf,
    pub data_dir_exists: bool,
    pub launcher_path: Option<PathBuf>,
    pub patchline: String,
    /// `user_data` as currently configured in `patchline.json`.
    pub configured_user_data_dir: Option<PathBuf>,
    /// `<data dir>/UserData`.
    pub default_user_data_dir: PathBuf,
    /// The installed game for the active patchline.
    pub game: Option<GameInstall>,
    pub installed_patchlines: Vec<String>,
    pub processes: ProcessStatus,
}

/// The Hytale data folder, the official launcher's `patchline.json` in it, and the patchline it plays.
fn locate(data_dir_override: Option<&Path>) -> (PathBuf, Option<PatchlineFile>, String) {
    let data_dir =
        data_dir_override.map(Path::to_path_buf).or_else(default_data_dir).unwrap_or_else(|| PathBuf::from("Hytale"));
    let patchline_file = PatchlineFile::read(&data_dir).unwrap_or_else(|err| {
        tracing::warn!("could not read patchline.json: {err}");
        None
    });
    let patchline =
        patchline_file.as_ref().map(|p| p.patchline().to_string()).unwrap_or_else(|| DEFAULT_PATCHLINE.to_string());
    (data_dir, patchline_file, patchline)
}

/// The installed game, for the patchline the official launcher plays.
pub fn installed_game(data_dir_override: Option<&Path>) -> Option<GameInstall> {
    let (data_dir, _, patchline) = locate(data_dir_override);
    find_game(&data_dir, &patchline)
}

/// Inspect the machine. Never fails: missing pieces are reported as `None`/`false`.
pub fn detect(data_dir_override: Option<&Path>, launcher_override: Option<&Path>) -> HytaleEnvironment {
    let (data_dir, patchline_file, patchline) = locate(data_dir_override);
    let launcher_path = launcher_override.map(Path::to_path_buf).filter(|p| p.exists()).or_else(default_launcher_path);
    HytaleEnvironment {
        data_dir_exists: data_dir.is_dir(),
        configured_user_data_dir: patchline_file.as_ref().and_then(PatchlineFile::user_data),
        default_user_data_dir: data_dir.join(DEFAULT_USER_DATA_DIR),
        game: find_game(&data_dir, &patchline),
        installed_patchlines: installed_patchlines(&data_dir),
        processes: process_status(),
        launcher_path,
        patchline,
        data_dir,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_patchline_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = PatchlineFile::path_in(dir.path());
        fs::write(&path, r#"{"patchline":"release","user_data":"C:\\Users\\X\\UserData","extra":42}"#).unwrap();
        let pf = PatchlineFile::read(dir.path()).unwrap().unwrap();
        assert_eq!(pf.patchline(), "release");
        assert_eq!(pf.user_data().unwrap(), PathBuf::from(r"C:\Users\X\UserData"));

        fs::write(&path, r#"{"patchline":""}"#).unwrap();
        let pf = PatchlineFile::read(dir.path()).unwrap().unwrap();
        assert_eq!(pf.patchline(), DEFAULT_PATCHLINE);
        assert_eq!(pf.user_data(), None);
    }

    #[test]
    fn find_game_requires_client() {
        let dir = tempfile::tempdir().unwrap();
        assert!(find_game(dir.path(), "release").is_none());
        let client_dir = dir.path().join("install/release/package/game/latest/Client");
        fs::create_dir_all(&client_dir).unwrap();
        fs::write(client_dir.join("HytaleClient.exe"), b"").unwrap();
        let game = find_game(dir.path(), "release").unwrap();
        assert_eq!(game.patchline, "release");
        assert_eq!(installed_patchlines(dir.path()), vec!["release".to_string()]);
    }
}
