use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Mutex, RwLock};
use std::time::{Duration, Instant};

use infinite_core::curseforge::CurseForge;
use infinite_core::download;
use infinite_core::hytale::{self, HytaleEnvironment};
use infinite_core::instance::InstanceStore;
use infinite_core::launch::{LaunchPhase, LaunchSession};
use infinite_core::paths::AppPaths;
use infinite_core::progress::{Progress, ProgressUpdate};
use infinite_core::settings::Settings;
use infinite_core::{Error, Result};
use serde::Serialize;
use tauri::{AppHandle, Emitter};

pub const USER_AGENT: &str = concat!("HytaleInfiniteLauncher/", env!("CARGO_PKG_VERSION"));

/// What Hytale: Infinite is doing with the official launcher during a launch session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Assist {
    /// Nothing: the game is running, or the player presses PLAY in the official launcher.
    Off,
    /// Starting the game through the official launcher, out of sight.
    Starting,
    /// The official launcher is updating Hytale; the game starts when it's done.
    Updating,
    /// The official launcher is on screen for the player to sign in; the game starts after.
    SignIn,
    /// The official launcher is on screen because it needs the player.
    NeedsYou,
}

/// The live launch session plus the last phase we reported to the UI.
#[derive(Debug, Clone)]
pub struct ActiveSession {
    pub session: LaunchSession,
    pub phase: LaunchPhase,
    pub assist: Assist,
}

pub struct AppState {
    pub paths: AppPaths,
    pub store: InstanceStore,
    pub settings: RwLock<Settings>,
    pub http: reqwest::Client,
    pub session: Mutex<Option<ActiveSession>>,
    /// A `.infpack` passed on the command line (file association), waiting for the UI.
    pub pending_open: Mutex<Option<PathBuf>>,
    busy: Mutex<HashSet<String>>,
}

impl AppState {
    pub fn init() -> Result<Self> {
        let paths = AppPaths::default_location()?;
        paths.ensure()?;
        let settings = Settings::load(&paths);
        let http = download::http_client(USER_AGENT)?;
        Ok(Self {
            store: InstanceStore::new(paths.instances()),
            settings: RwLock::new(settings),
            http,
            session: Mutex::new(None),
            pending_open: Mutex::new(None),
            busy: Mutex::new(HashSet::new()),
            paths,
        })
    }

    pub fn settings(&self) -> Settings {
        self.settings.read().expect("settings lock").clone()
    }

    pub fn environment(&self) -> HytaleEnvironment {
        let s = self.settings();
        hytale::detect(s.hytale_data_dir.as_deref(), s.official_launcher_path.as_deref())
    }

    /// The installed Hytale's version, if it can be told.
    pub fn game_version(&self) -> Option<String> {
        hytale::installed_game(self.settings().hytale_data_dir.as_deref())?.version
    }

    pub fn curseforge(&self) -> Option<CurseForge> {
        self.settings().curseforge_key().map(|key| CurseForge::new(self.http.clone(), key))
    }

    pub fn active_session(&self) -> Option<ActiveSession> {
        self.session.lock().expect("session lock").clone()
    }

    /// Mark an instance as busy for the guard's lifetime (one long operation at a time).
    pub fn begin_op(&self, id: &str) -> Result<OpGuard<'_>> {
        let mut busy = self.busy.lock().expect("busy lock");
        if !busy.insert(id.to_string()) {
            return Err(Error::Busy(id.to_string()));
        }
        Ok(OpGuard { state: self, id: id.to_string() })
    }

    pub fn is_busy(&self, id: &str) -> bool {
        self.busy.lock().expect("busy lock").contains(id)
    }
}

pub struct OpGuard<'a> {
    state: &'a AppState,
    id: String,
}

impl Drop for OpGuard<'_> {
    fn drop(&mut self) {
        if let Ok(mut busy) = self.state.busy.lock() {
            busy.remove(&self.id);
        }
    }
}

/// Forwards core progress updates to the frontend as `progress` events, throttling the
/// per-chunk download updates to ~10/s.
pub struct EventProgress {
    app: AppHandle,
    last: Mutex<Instant>,
}

impl EventProgress {
    pub fn new(app: AppHandle) -> Self {
        Self { app, last: Mutex::new(Instant::now() - Duration::from_secs(1)) }
    }
}

impl Progress for EventProgress {
    fn report(&self, update: ProgressUpdate) {
        let throttle = update.stage == "downloading" && update.done < update.total;
        if throttle {
            let mut last = self.last.lock().expect("progress lock");
            if last.elapsed() < Duration::from_millis(100) {
                return;
            }
            *last = Instant::now();
        }
        let _ = self.app.emit("progress", update);
    }
}

/// Error shape sent to the frontend.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CmdError {
    pub code: String,
    pub message: String,
}

impl From<Error> for CmdError {
    fn from(e: Error) -> Self {
        Self { code: e.code().to_string(), message: e.to_string() }
    }
}

impl From<tauri::Error> for CmdError {
    fn from(e: tauri::Error) -> Self {
        Self { code: "tauri".into(), message: e.to_string() }
    }
}

impl From<tokio::task::JoinError> for CmdError {
    fn from(e: tokio::task::JoinError) -> Self {
        Self { code: "internal".into(), message: e.to_string() }
    }
}

pub type CmdResult<T> = std::result::Result<T, CmdError>;
