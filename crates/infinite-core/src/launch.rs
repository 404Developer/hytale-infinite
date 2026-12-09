//! Launching Hytale through the official Hytale Launcher.
//!
//! The Hytale EULA requires the game to be installed and signed in to via the official launcher,
//! so we never start the client ourselves and never touch account data. Instead:
//!
//! 1. For a modpack, link the instance's `Mods`, `Saves` and `Configs` into the game's UserData
//!    folder, with the player's own parked meanwhile (see [`crate::pack_folders`]).
//! 2. Have the official launcher start the game. On Windows it starts out of sight and its PLAY
//!    button is pressed for the player (see [`crate::official_launcher`]); elsewhere the player
//!    presses PLAY there. It signs in and starts the game as it always does.
//! 3. When the game has exited, put the player's own folders back.
//!
//! The session is saved before anything changes, so a crash or reboot mid-session is repaired on
//! the next start.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Serialize};

use crate::error::{Error, IoContext, Result};
use crate::fsutil::{is_within, now_unix, read_json, write_json_pretty};
use crate::hytale::{HytaleEnvironment, ProcessStatus};
use crate::pack_folders::{self, Unlinked};
use crate::paths::AppPaths;

pub const VANILLA_TARGET: &str = "vanilla";

/// Consecutive idle polls required before a session counts as finished. Guards against the
/// official launcher briefly disappearing while it restarts to update itself.
pub const IDLE_POLLS_TO_FINISH: u32 = 3;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LaunchSession {
    /// `vanilla` or an instance id.
    pub target: String,
    /// The game's UserData folder the instance's folders are linked into; `None` for vanilla.
    #[serde(default)]
    pub linked_into: Option<PathBuf>,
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
    /// On the way to PLAY in the official launcher.
    WaitingForPlay,
    /// The game is running.
    Playing,
    /// The game has come and gone (or the official launcher was closed without it): time to
    /// put things back.
    Finished,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum RestoreOutcome {
    /// Nothing had been changed.
    NothingToRestore,
    /// The player's own folders are back.
    Restored,
    /// Something took the place of the player's folders meanwhile, so some of them stay parked.
    LeftAlone,
}

/// How to open the official launcher.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenMode {
    /// On screen, for the player to press PLAY.
    Visible,
    /// Out of sight, for us to press PLAY (Windows only; elsewhere the same as `Visible`).
    Hidden,
}

/// The UserData folder the official launcher gives the game: the one it last recorded in
/// `patchline.json`, or its default.
pub fn game_user_data_dir(env: &HytaleEnvironment, paths: &AppPaths) -> PathBuf {
    env.configured_user_data_dir
        .clone()
        // Earlier versions of Hytale: Infinite pointed this at an instance; that's never the game's.
        .filter(|dir| !is_within(dir, &paths.instances()))
        .unwrap_or_else(|| env.default_user_data_dir.clone())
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

/// Get the game's folders ready for `target` and start the official launcher (unless it's
/// running and `mode` is `Hidden`: then the caller drives the open one). `instance_user_data` is
/// the instance's UserData folder, `None` for the unmodded game.
pub fn start(
    paths: &AppPaths,
    env: &HytaleEnvironment,
    target: &str,
    instance_user_data: Option<&Path>,
    mode: OpenMode,
) -> Result<LaunchSession> {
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

    let user_data = game_user_data_dir(env, paths);
    let session = LaunchSession {
        target: target.to_string(),
        linked_into: instance_user_data.map(|_| user_data.clone()),
        started_at: now_unix(),
        saw_launcher: env.processes.launcher_running,
        saw_game: false,
        game_started_at: None,
        idle_polls: 0,
    };
    // Saved before anything changes, so a crash part-way is undone on the next start.
    save_session(paths, &session)?;
    let prepared = match instance_user_data {
        Some(instance) => pack_folders::link(&user_data, instance, &paths.instances()),
        // The unmodded game gets the player's own folders, whatever an earlier session left.
        None => match pack_folders::unlink(&user_data, &paths.instances()) {
            Ok(Unlinked::Stuck(stuck)) => Err(pack_folders::stuck_error(&user_data, &stuck)),
            other => other.map(|_| ()),
        },
    };
    if let Err(err) = prepared {
        let _ = finish(paths, &session);
        return Err(err);
    }

    // Starting it again while it runs brings its window to the front, which only helps when the
    // player is meant to see it.
    let spawn = !env.processes.launcher_running || mode == OpenMode::Visible;
    if spawn && let Err(err) = spawn_official_launcher(&launcher, mode) {
        let _ = finish(paths, &session);
        return Err(err);
    }
    Ok(session)
}

fn spawn_official_launcher(path: &Path, mode: OpenMode) -> Result<()> {
    #[cfg(windows)]
    if mode == OpenMode::Hidden {
        return crate::official_launcher::spawn_hidden(path);
    }
    let _ = mode;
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
    } else if processes.launcher_running && !session.saw_game {
        session.idle_polls = 0;
        LaunchPhase::WaitingForPlay
    } else {
        // The game has come and gone (the official launcher may stay open), or nothing runs at
        // all. Give the official launcher time to appear after we start it.
        let grace_over = now_unix().saturating_sub(session.started_at) >= 20;
        if session.saw_launcher || session.saw_game || grace_over {
            session.idle_polls += 1;
        }
        if session.idle_polls >= IDLE_POLLS_TO_FINISH {
            LaunchPhase::Finished
        } else if session.saw_game {
            LaunchPhase::Playing
        } else {
            LaunchPhase::WaitingForPlay
        }
    };
    let changed = *session != before;
    (phase, changed)
}

/// Put the player's own folders back (if this session changed them) and clear the session. If
/// that fails the session stays saved, so it can be tried again.
pub fn finish(paths: &AppPaths, session: &LaunchSession) -> Result<RestoreOutcome> {
    let outcome = match &session.linked_into {
        None => RestoreOutcome::NothingToRestore,
        Some(user_data) => match pack_folders::unlink(user_data, &paths.instances())? {
            Unlinked::Nothing => RestoreOutcome::NothingToRestore,
            Unlinked::Restored => RestoreOutcome::Restored,
            Unlinked::Stuck(_) => RestoreOutcome::LeftAlone,
        },
    };
    let file = paths.launch_session_file();
    if file.exists() {
        fs::remove_file(&file).at(&file)?;
    }
    Ok(outcome)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixture {
        tmp: tempfile::TempDir,
        paths: AppPaths,
        env: HytaleEnvironment,
    }

    /// A Hytale folder with the player's own mods, and an official launcher that is already
    /// running (so nothing gets started).
    fn fixture() -> Fixture {
        let tmp = tempfile::tempdir().unwrap();
        let paths = AppPaths::new(tmp.path().join("app"));
        paths.ensure().unwrap();
        let data_dir = tmp.path().join("Hytale");
        fs::create_dir_all(data_dir.join("UserData/Mods")).unwrap();
        fs::write(data_dir.join("UserData/Mods/mine.jar"), b"mine").unwrap();
        let launcher = tmp.path().join("hytale-launcher.exe");
        fs::write(&launcher, b"").unwrap();
        let env = HytaleEnvironment {
            data_dir: data_dir.clone(),
            data_dir_exists: true,
            launcher_path: Some(launcher),
            patchline: "release".into(),
            configured_user_data_dir: None,
            default_user_data_dir: data_dir.join("UserData"),
            game: None,
            installed_patchlines: vec![],
            processes: ProcessStatus { launcher_running: true, game_running: false },
        };
        Fixture { tmp, paths, env }
    }

    fn instance(f: &Fixture) -> PathBuf {
        let dir = f.paths.instances().join("pack/UserData");
        fs::create_dir_all(dir.join("Mods")).unwrap();
        fs::write(dir.join("Mods/pack.jar"), b"pack").unwrap();
        dir
    }

    #[test]
    fn a_pack_session_links_its_folders_until_finished() {
        let f = fixture();
        let inst = instance(&f);
        let session = start(&f.paths, &f.env, "pack", Some(&inst), OpenMode::Hidden).unwrap();
        let user_data = f.env.default_user_data_dir.clone();
        assert_eq!(session.linked_into.as_deref(), Some(user_data.as_path()));
        assert!(user_data.join("Mods/pack.jar").is_file());
        assert!(!user_data.join("Mods/mine.jar").exists());
        assert_eq!(load_session(&f.paths), Some(session.clone()));

        assert_eq!(finish(&f.paths, &session).unwrap(), RestoreOutcome::Restored);
        assert!(user_data.join("Mods/mine.jar").is_file());
        assert!(load_session(&f.paths).is_none());
    }

    #[test]
    fn vanilla_gets_the_players_own_folders() {
        let f = fixture();
        let inst = instance(&f);
        // Left over from a session whose record was lost.
        pack_folders::link(&f.env.default_user_data_dir, &inst, &f.paths.instances()).unwrap();
        let session = start(&f.paths, &f.env, VANILLA_TARGET, None, OpenMode::Hidden).unwrap();
        assert_eq!(session.linked_into, None);
        assert!(f.env.default_user_data_dir.join("Mods/mine.jar").is_file());
        assert_eq!(finish(&f.paths, &session).unwrap(), RestoreOutcome::NothingToRestore);
    }

    #[test]
    fn the_folder_the_official_launcher_recorded_is_used() {
        let mut f = fixture();
        let custom = f.tmp.path().join("Elsewhere/UserData");
        f.env.configured_user_data_dir = Some(custom.clone());
        assert_eq!(game_user_data_dir(&f.env, &f.paths), custom);
        // Never an instance's, which older versions of Hytale: Infinite recorded there.
        f.env.configured_user_data_dir = Some(f.paths.instances().join("pack/UserData"));
        assert_eq!(game_user_data_dir(&f.env, &f.paths), f.env.default_user_data_dir);
    }

    #[test]
    fn start_refuses_while_the_game_runs_or_a_session_is_on() {
        let mut f = fixture();
        let inst = instance(&f);
        f.env.processes.game_running = true;
        assert!(matches!(
            start(&f.paths, &f.env, "pack", Some(&inst), OpenMode::Hidden).unwrap_err(),
            Error::GameRunning
        ));
        assert!(f.env.default_user_data_dir.join("Mods/mine.jar").is_file(), "nothing changed");

        f.env.processes.game_running = false;
        let session = start(&f.paths, &f.env, "pack", Some(&inst), OpenMode::Hidden).unwrap();
        assert!(matches!(
            start(&f.paths, &f.env, VANILLA_TARGET, None, OpenMode::Hidden).unwrap_err(),
            Error::Busy(_)
        ));
        finish(&f.paths, &session).unwrap();
    }

    #[test]
    fn poll_phases() {
        let fresh = || LaunchSession {
            target: "x".into(),
            linked_into: None,
            started_at: now_unix(),
            saw_launcher: false,
            saw_game: false,
            game_started_at: None,
            idle_polls: 0,
        };
        let none = ProcessStatus::default();
        let launcher = ProcessStatus { launcher_running: true, game_running: false };
        let game = ProcessStatus { launcher_running: false, game_running: true };

        // Before the official launcher shows up, idle polls don't count.
        let mut s = fresh();
        assert_eq!(poll(&mut s, none).0, LaunchPhase::WaitingForPlay);
        assert_eq!(s.idle_polls, 0);
        assert_eq!(poll(&mut s, launcher).0, LaunchPhase::WaitingForPlay);
        assert_eq!(poll(&mut s, game).0, LaunchPhase::Playing);
        assert!(s.saw_game);
        // The game has quit; the official launcher staying open doesn't keep the session going.
        assert_eq!(poll(&mut s, launcher).0, LaunchPhase::Playing);
        assert_eq!(poll(&mut s, none).0, LaunchPhase::Playing);
        assert_eq!(poll(&mut s, none).0, LaunchPhase::Finished);

        // Closing the official launcher without playing ends the session too.
        let mut s = fresh();
        assert_eq!(poll(&mut s, launcher).0, LaunchPhase::WaitingForPlay);
        assert_eq!(poll(&mut s, none).0, LaunchPhase::WaitingForPlay);
        assert_eq!(poll(&mut s, none).0, LaunchPhase::WaitingForPlay);
        assert_eq!(poll(&mut s, none).0, LaunchPhase::Finished);
    }
}
