//! Launching Hytale through the official Hytale Launcher.
//!
//! The Hytale EULA requires the game to be installed and authenticated via the official launcher,
//! so we never start the client ourselves and never touch account data. Instead:
//!
//! 1. Point the official launcher's user data folder (`user_data` in `patchline.json`, the same
//!    setting players can change in its settings) at the selected instance's `UserData`.
//! 2. Start the official launcher. The player presses PLAY there; it signs in and starts the game
//!    with the instance's mods, worlds and configs.
//! 3. When the official launcher and the game have both exited, put `user_data` back.
//!
//! The session is persisted, so a crash or reboot mid-session is repaired on the next start.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Serialize};

use crate::error::{Error, IoContext, Result};
use crate::fsutil::{is_within, now_unix, read_json, same_path, write_json_pretty};
use crate::hytale::{HytaleEnvironment, PatchlineFile, ProcessStatus};
use crate::paths::AppPaths;
use crate::settings::Settings;

pub const VANILLA_TARGET: &str = "vanilla";

/// Consecutive "nothing running" polls required before a session counts as finished.
/// Guards against the official launcher briefly disappearing while it restarts to self-update.
pub const IDLE_POLLS_TO_FINISH: u32 = 3;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LaunchSession {
    /// `vanilla` or an instance id.
    pub target: String,
    pub patchline_file: PathBuf,
    /// `user_data` before we changed it (`None` if the key was absent).
    pub original_user_data: Option<String>,
    /// What we set; `None` if no change was needed.
    pub applied_user_data: Option<String>,
    pub started_at: u64,
    #[serde(default)]
    pub saw_launcher: bool,
    #[serde(default)]
    pub saw_game: bool,
    #[serde(default)]
    pub game_started_at: Option<u64>,
    #[serde(default)]
    pub idle_polls: u32,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum LaunchPhase {
    /// The official launcher is open; waiting for the player to press PLAY.
    WaitingForPlay,
    /// The game is running.
    Playing,
    /// Everything has exited; time to restore.
    Finished,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum RestoreOutcome {
    /// We hadn't changed anything.
    NothingToRestore,
    /// `user_data` was put back.
    Restored,
    /// Someone else changed `user_data` meanwhile, so we left it alone.
    LeftAlone,
}

/// The UserData folder for the unmodded game.
pub fn vanilla_user_data_dir(
    env: &HytaleEnvironment,
    settings: &Settings,
    paths: &AppPaths,
    session: Option<&LaunchSession>,
) -> PathBuf {
    if let Some(dir) = &settings.vanilla_user_data_dir {
        return dir.clone();
    }
    if let Some(orig) = session.and_then(|s| s.original_user_data.as_ref())
        && !is_within(Path::new(orig), &paths.instances())
    {
        return PathBuf::from(orig);
    }
    if let Some(current) = &env.configured_user_data_dir
        && !is_within(current, &paths.instances())
    {
        return current.clone();
    }
    env.default_user_data_dir.clone()
}

pub fn load_session(paths: &AppPaths) -> Option<LaunchSession> {
    let file = paths.launch_session_file();
    if !file.is_file() {
        return None;
    }
    match read_json(&file) {
        Ok(s) => Some(s),
        Err(err) => {
            tracing::warn!("discarding unreadable launch session: {err}");
            let _ = fs::remove_file(&file);
            None
        }
    }
}

pub fn save_session(paths: &AppPaths, session: &LaunchSession) -> Result<()> {
    write_json_pretty(&paths.launch_session_file(), session)
}

/// Prepare the official launcher for `target` and start it.
pub fn start(paths: &AppPaths, env: &HytaleEnvironment, target: &str, user_data_dir: &Path) -> Result<LaunchSession> {
    if env.processes.game_running {
        return Err(Error::GameRunning);
    }
    if load_session(paths).is_some() {
        return Err(Error::Busy("a game session".into()));
    }
    let launcher = env.launcher_path.clone().filter(|p| p.exists()).ok_or(Error::OfficialLauncherNotFound)?;
    if !env.data_dir_exists {
        return Err(Error::HytaleNotFound(env.data_dir.clone()));
    }
    fs::create_dir_all(user_data_dir).at(user_data_dir)?;

    let mut patchline =
        PatchlineFile::read(&env.data_dir)?.unwrap_or_else(|| PatchlineFile::new_default(&env.data_dir));
    let original = patchline.user_data();
    let already_pointing_there = match &original {
        Some(o) => same_path(o, user_data_dir),
        None => same_path(user_data_dir, &env.default_user_data_dir),
    };

    let mut session = LaunchSession {
        target: target.to_string(),
        patchline_file: patchline.path.clone(),
        original_user_data: original.as_ref().map(|p| p.to_string_lossy().into_owned()),
        applied_user_data: None,
        started_at: now_unix(),
        saw_launcher: env.processes.launcher_running,
        saw_game: false,
        game_started_at: None,
        idle_polls: 0,
    };

    if !already_pointing_there {
        // The official launcher reads patchline.json at startup and may rewrite it on exit, so it
        // must not be running while we switch folders.
        if env.processes.launcher_running {
            return Err(Error::OfficialLauncherRunning);
        }
        if patchline.path.is_file() {
            let backup = paths.patchline_backup_file();
            fs::create_dir_all(paths.state()).at(paths.state())?;
            fs::copy(&patchline.path, &backup).at(&backup)?;
        }
        patchline.set_user_data(Some(user_data_dir));
        patchline.write()?;
        session.applied_user_data = Some(user_data_dir.to_string_lossy().into_owned());
    }
    save_session(paths, &session)?;

    if let Err(err) = spawn_official_launcher(&launcher) {
        let _ = finish(paths, &session);
        return Err(err);
    }
    Ok(session)
}

fn spawn_official_launcher(path: &Path) -> Result<()> {
    #[cfg(target_os = "macos")]
    let mut cmd = {
        let mut c = Command::new("open");
        c.arg("-a").arg(path);
        c
    };
    #[cfg(not(target_os = "macos"))]
    let mut cmd = Command::new(path);
    if let Some(dir) = path.parent() {
        cmd.current_dir(dir);
    }
    cmd.spawn().at(path)?;
    Ok(())
}

/// Advance the session state from a process snapshot. Returns the phase and whether the session
/// changed (and should be saved).
pub fn poll(session: &mut LaunchSession, processes: ProcessStatus) -> (LaunchPhase, bool) {
    let before = session.clone();
    if processes.launcher_running {
        session.saw_launcher = true;
    }
    if processes.game_running {
        session.saw_game = true;
        session.game_started_at.get_or_insert_with(now_unix);
    }
    let phase = if processes.game_running {
        session.idle_polls = 0;
        LaunchPhase::Playing
    } else if processes.launcher_running {
        session.idle_polls = 0;
        LaunchPhase::WaitingForPlay
    } else {
        // Give the official launcher time to appear after we spawn it.
        let grace_over = now_unix().saturating_sub(session.started_at) >= 20;
        if session.saw_launcher || session.saw_game || grace_over {
            session.idle_polls += 1;
        }
        if session.idle_polls >= IDLE_POLLS_TO_FINISH { LaunchPhase::Finished } else { LaunchPhase::WaitingForPlay }
    };
    let changed = *session != before;
    (phase, changed)
}

/// Undo our `user_data` change (if it's still ours) and clear the session.
pub fn finish(paths: &AppPaths, session: &LaunchSession) -> Result<RestoreOutcome> {
    let outcome = match &session.applied_user_data {
        None => RestoreOutcome::NothingToRestore,
        Some(applied) => match PatchlineFile::read_at(&session.patchline_file)? {
            None => RestoreOutcome::NothingToRestore,
            Some(mut pf) => {
                let still_ours = pf.user_data().is_some_and(|cur| same_path(&cur, Path::new(applied)));
                if still_ours {
                    pf.set_user_data(session.original_user_data.as_deref().map(Path::new));
                    pf.write()?;
                    RestoreOutcome::Restored
                } else {
                    RestoreOutcome::LeftAlone
                }
            }
        },
    };
    let file = paths.launch_session_file();
    if file.exists() {
        fs::remove_file(&file).at(&file)?;
    }
    Ok(outcome)
}

/// On startup: finish a session left over from a crash, if nothing is running any more.
pub fn recover_stale_session(paths: &AppPaths, processes: ProcessStatus) -> Result<Option<RestoreOutcome>> {
    match load_session(paths) {
        Some(session) if !processes.launcher_running && !processes.game_running => Ok(Some(finish(paths, &session)?)),
        _ => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env_for(data_dir: &Path) -> HytaleEnvironment {
        HytaleEnvironment {
            data_dir: data_dir.to_path_buf(),
            data_dir_exists: true,
            launcher_path: None,
            patchline: "release".into(),
            configured_user_data_dir: None,
            default_user_data_dir: data_dir.join("UserData"),
            game: None,
            installed_patchlines: vec![],
            processes: ProcessStatus::default(),
        }
    }

    #[test]
    fn finish_restores_only_our_change() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = AppPaths::new(tmp.path().join("app"));
        paths.ensure().unwrap();
        let hytale = tmp.path().join("Hytale");
        fs::create_dir_all(&hytale).unwrap();
        let pl = PatchlineFile::path_in(&hytale);
        fs::write(&pl, r#"{"patchline":"release","user_data":"C:\\Original\\UserData"}"#).unwrap();

        let session = LaunchSession {
            target: "x".into(),
            patchline_file: pl.clone(),
            original_user_data: Some(r"C:\Original\UserData".into()),
            applied_user_data: Some(r"C:\Instances\x\UserData".into()),
            started_at: 0,
            saw_launcher: true,
            saw_game: true,
            game_started_at: None,
            idle_polls: 0,
        };

        // Simulate our switch, then restore.
        let mut pf = PatchlineFile::read(&hytale).unwrap().unwrap();
        pf.set_user_data(Some(Path::new(r"C:\Instances\x\UserData")));
        pf.write().unwrap();
        save_session(&paths, &session).unwrap();
        assert_eq!(finish(&paths, &session).unwrap(), RestoreOutcome::Restored);
        assert_eq!(fs::read_to_string(&pl).unwrap(), r#"{"patchline":"release","user_data":"C:\\Original\\UserData"}"#);
        assert!(load_session(&paths).is_none());

        // If the player pointed it somewhere else meanwhile, leave it.
        fs::write(&pl, r#"{"patchline":"release","user_data":"D:\\Elsewhere"}"#).unwrap();
        assert_eq!(finish(&paths, &session).unwrap(), RestoreOutcome::LeftAlone);
        assert!(fs::read_to_string(&pl).unwrap().contains("Elsewhere"));
    }

    #[test]
    fn start_refuses_when_launcher_running_and_switch_needed() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = AppPaths::new(tmp.path().join("app"));
        paths.ensure().unwrap();
        let hytale = tmp.path().join("Hytale");
        fs::create_dir_all(&hytale).unwrap();
        let fake_launcher = tmp.path().join("launcher.exe");
        fs::write(&fake_launcher, b"").unwrap();
        let mut env = env_for(&hytale);
        env.launcher_path = Some(fake_launcher);
        env.processes.launcher_running = true;
        let err = start(&paths, &env, "inst", &tmp.path().join("inst/UserData")).unwrap_err();
        assert!(matches!(err, Error::OfficialLauncherRunning));
        assert!(!PatchlineFile::path_in(&hytale).exists(), "nothing written");

        env.processes.launcher_running = false;
        env.processes.game_running = true;
        assert!(matches!(
            start(&paths, &env, "inst", &tmp.path().join("inst/UserData")).unwrap_err(),
            Error::GameRunning
        ));
    }

    #[test]
    fn poll_phases() {
        let mut s = LaunchSession {
            target: "x".into(),
            patchline_file: PathBuf::new(),
            original_user_data: None,
            applied_user_data: None,
            started_at: now_unix(),
            saw_launcher: false,
            saw_game: false,
            game_started_at: None,
            idle_polls: 0,
        };
        let none = ProcessStatus::default();
        let launcher = ProcessStatus { launcher_running: true, game_running: false };
        let game = ProcessStatus { launcher_running: false, game_running: true };

        // Before the launcher shows up, idle polls don't count.
        assert_eq!(poll(&mut s, none).0, LaunchPhase::WaitingForPlay);
        assert_eq!(s.idle_polls, 0);
        assert_eq!(poll(&mut s, launcher).0, LaunchPhase::WaitingForPlay);
        assert_eq!(poll(&mut s, game).0, LaunchPhase::Playing);
        assert!(s.saw_game);
        assert_eq!(poll(&mut s, none).0, LaunchPhase::WaitingForPlay);
        assert_eq!(poll(&mut s, none).0, LaunchPhase::WaitingForPlay);
        assert_eq!(poll(&mut s, none).0, LaunchPhase::Finished);
    }
}
