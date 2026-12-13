//! One-click PLAY on Windows: starts the game through the official Hytale Launcher without
//! showing it.
//!
//! For each launch a thread waits for the official launcher's window, keeps it out of sight and
//! presses its PLAY button (UPDATE first, when Hytale needs an update). Once the game is running
//! the official launcher is closed. When it needs the player, to sign in for example, it is
//! brought on screen and the session card says why; after signing in, PLAY is still pressed for
//! them. An official launcher that was already open is used as it is, or started afresh if it's
//! on a page without PLAY. See `infinite_core::official_launcher` for how the window is driven.
//!
//! The official launcher may have just updated Hytale. If the mods about to play aren't made for
//! that version, PLAY isn't pressed: the launch starts over instead (see `mod_fit.rs`).

use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use infinite_core::hytale;
use infinite_core::launch::VANILLA_TARGET;
use infinite_core::mod_fit::Game;
use infinite_core::official_launcher::{self, Automation, LauncherView, LauncherWindow, MainButton, Tucked};
use tauri::{AppHandle, Emitter, Manager};

use crate::commands::{LaunchStateEvent, SessionView};
use crate::state::{AppState, Assist};
use crate::{mod_fit, watcher, world_mods};

const TICK: Duration = Duration::from_millis(400);
/// How often to look at the official launcher once it's in the player's hands.
const HANDED_TICK: Duration = Duration::from_secs(2);
/// How long the official launcher may take to open its window.
const WINDOW_TIMEOUT: Duration = Duration::from_secs(45);
/// How long it may show something we don't recognise before the player is asked to look.
const SCREEN_TIMEOUT: Duration = Duration::from_secs(25);
/// How long an official launcher that was already open may show a page without PLAY before it is
/// started afresh.
const RESTART_AFTER: Duration = Duration::from_secs(5);
/// A disabled PLAY this long means it's installing or checking something, not just starting up.
const BUSY_MEANS_UPDATING: Duration = Duration::from_secs(4);
/// After pressing PLAY: press again if nothing happened by then (once), give up after the other.
const REPRESS_AFTER: Duration = Duration::from_secs(20);
const GAME_TIMEOUT: Duration = Duration::from_secs(90);
/// Let the official launcher finish its own work after starting the game before closing it.
const CLOSE_DELAY: Duration = Duration::from_secs(3);
/// Updates and signing in can take a while; after this we leave it to the player.
const GIVE_UP: Duration = Duration::from_secs(60 * 60);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    /// Waiting for the official launcher to show PLAY.
    Opening,
    /// PLAY pressed; waiting for the game.
    Pressed,
    /// It's updating Hytale; PLAY comes after.
    Updating,
    /// On screen for the player to sign in; PLAY is pressed when it appears.
    SignIn,
    /// On screen for the player; we only watch for the game.
    Handed,
}

/// Start driving the official launcher for the session that started at `session`. `restart_with`
/// is the official launcher's path when it was already open, so it can be started afresh if
/// it's on a page without PLAY.
pub fn spawn(app: AppHandle, session: u64, restart_with: Option<PathBuf>) {
    let started = thread::Builder::new().name("autoplay".into()).spawn(move || match Automation::new() {
        Ok(automation) => run(&app, session, &automation, restart_with),
        Err(err) => {
            tracing::warn!("can't drive the Hytale Launcher, showing it instead: {err}");
            let deadline = Instant::now() + WINDOW_TIMEOUT;
            while Instant::now() < deadline && assist_of(&app, session).is_some() {
                if let Some(w) = LauncherWindow::find() {
                    w.bring_out(None);
                    break;
                }
                thread::sleep(TICK);
            }
            set_assist(&app, session, Assist::NeedsYou);
        }
    });
    if let Err(err) = started {
        tracing::error!("could not start the autoplay thread: {err}");
    }
}

fn run(app: &AppHandle, session: u64, automation: &Automation, mut restart_with: Option<PathBuf>) {
    let begun = Instant::now();
    let mut opened_at = Instant::now();
    let mut stage = Stage::Opening;
    let mut window: Option<LauncherWindow> = None;
    let mut tucked: Option<Tucked> = None;
    let mut understood_at = Instant::now();
    let mut busy_since: Option<Instant> = None;
    let mut pressed_at: Option<Instant> = None;
    let mut presses = 0u32;
    let mut game_seen: Option<Instant> = None;
    let mut looked_at = Instant::now();

    loop {
        thread::sleep(TICK);
        let Some(assist) = assist_of(app, session) else {
            // The session ended without us seeing the game through: don't leave the official
            // launcher running out of sight.
            if let (Some(w), Some(t)) = (window, tucked)
                && LauncherWindow::find() == Some(w)
            {
                w.close(Some(t));
            }
            return;
        };

        if hytale::process_status().game_running {
            // The game is up: once the official launcher has had a moment, close it.
            let seen = *game_seen.get_or_insert_with(Instant::now);
            if seen.elapsed() >= CLOSE_DELAY {
                if let Some(w) = LauncherWindow::find() {
                    w.close(tucked.filter(|_| window == Some(w)));
                }
                set_assist(app, session, Assist::Off);
                return;
            }
            continue;
        }
        game_seen = None;

        if assist == Assist::NeedsYou && stage != Stage::Handed {
            // The player asked to see it (or we handed it over earlier).
            stage = Stage::Handed;
        }
        if begun.elapsed() > GIVE_UP {
            if stage != Stage::Handed
                && let Some(w) = LauncherWindow::find()
            {
                w.bring_out(tucked.take());
                set_assist(app, session, Assist::NeedsYou);
            }
            return;
        }

        let Some(w) = LauncherWindow::find() else {
            if window.is_none() && stage == Stage::Opening && opened_at.elapsed() > WINDOW_TIMEOUT {
                tracing::warn!("the Hytale Launcher didn't open a window");
                stage = Stage::Handed;
                set_assist(app, session, Assist::NeedsYou);
            }
            continue;
        };
        if window != Some(w) {
            // First sight, or it restarted (to update itself, say).
            window = Some(w);
            understood_at = Instant::now();
            tucked = matches!(stage, Stage::Opening | Stage::Pressed | Stage::Updating).then(|| w.tuck_away());
        }
        if tucked.is_some() && matches!(stage, Stage::Opening | Stage::Updating) && w.keep_tucked() {
            // We started it hidden, so it hid itself again when its page loaded.
            tracing::debug!("the Hytale Launcher hid itself; tucked it away again");
        }
        if stage == Stage::Handed {
            // The player may be updating Hytale there by hand.
            if looked_at.elapsed() > HANDED_TICK {
                looked_at = Instant::now();
                if automation.read(w).view == LauncherView::Main(MainButton::Play) && !can_go_ahead(app, session) {
                    return start_over(app, session, w, None);
                }
            }
            continue;
        }

        let screen = automation.read(w);
        if !matches!(screen.view, LauncherView::Main(MainButton::Busy)) {
            busy_since = None;
        }
        match &screen.view {
            LauncherView::Main(MainButton::Play) => {
                understood_at = Instant::now();
                let press = match stage {
                    Stage::Opening | Stage::Updating | Stage::SignIn => true,
                    Stage::Pressed => presses < 2 && pressed_at.is_some_and(|t| t.elapsed() > REPRESS_AFTER),
                    Stage::Handed => false,
                };
                if press && presses == 0 && !can_go_ahead(app, session) {
                    return start_over(app, session, w, tucked.take());
                }
                if press {
                    match screen.press_main() {
                        Ok(true) => {
                            presses += 1;
                            pressed_at = Some(Instant::now());
                            stage = Stage::Pressed;
                            set_assist(app, session, Assist::Starting);
                        }
                        Ok(false) => {}
                        Err(err) => tracing::warn!("pressing PLAY in the Hytale Launcher failed: {err}"),
                    }
                }
            }
            LauncherView::Main(MainButton::Update) => {
                understood_at = Instant::now();
                if stage != Stage::Updating {
                    match screen.press_main() {
                        Ok(true) => {
                            stage = Stage::Updating;
                            set_assist(app, session, Assist::Updating);
                        }
                        Ok(false) => {}
                        Err(err) => tracing::warn!("pressing UPDATE in the Hytale Launcher failed: {err}"),
                    }
                }
            }
            LauncherView::Main(MainButton::Busy) => {
                understood_at = Instant::now();
                let since = *busy_since.get_or_insert_with(Instant::now);
                if stage == Stage::Opening && since.elapsed() > BUSY_MEANS_UPDATING {
                    stage = Stage::Updating;
                    set_assist(app, session, Assist::Updating);
                }
            }
            LauncherView::SignIn => {
                understood_at = Instant::now();
                if stage != Stage::SignIn {
                    w.bring_out(tucked.take());
                    stage = Stage::SignIn;
                    set_assist(app, session, Assist::SignIn);
                }
            }
            LauncherView::Main(MainButton::Other(_)) | LauncherView::Unknown => {
                if stage == Stage::Opening
                    && understood_at.elapsed() > RESTART_AFTER
                    && let Some(path) = restart_with.take()
                {
                    tracing::info!("the Hytale Launcher was open on another page; starting it afresh");
                    restart(w, tucked.take(), &path);
                    window = None;
                    opened_at = Instant::now();
                    understood_at = Instant::now();
                    continue;
                }
                if stage != Stage::SignIn && understood_at.elapsed() > SCREEN_TIMEOUT {
                    tracing::info!("the Hytale Launcher shows something unexpected; handing it to the player");
                    w.bring_out(tucked.take());
                    stage = Stage::Handed;
                    set_assist(app, session, Assist::NeedsYou);
                }
            }
        }

        if stage == Stage::Pressed && pressed_at.is_some_and(|t| t.elapsed() > GAME_TIMEOUT) {
            tracing::info!("the game didn't start after pressing PLAY; handing the Hytale Launcher to the player");
            w.bring_out(tucked.take());
            stage = Stage::Handed;
            set_assist(app, session, Assist::NeedsYou);
        }
    }
}

/// Close the official launcher and wait for it to be gone.
fn close(window: LauncherWindow, tucked: Option<Tucked>) -> bool {
    window.close(tucked);
    let deadline = Instant::now() + Duration::from_secs(10);
    while hytale::process_status().launcher_running {
        if Instant::now() > deadline {
            tracing::warn!("the Hytale Launcher didn't close");
            return false;
        }
        thread::sleep(Duration::from_millis(250));
    }
    true
}

/// The Hytale that's about to play may be newer than at launch. Whether session `session` can go
/// ahead with it: if not, its instance has mods that aren't made for it, which the player doesn't
/// know yet.
fn can_go_ahead(app: &AppHandle, session: u64) -> bool {
    let state = app.state::<AppState>();
    let Some(active) = state.active_session().filter(|a| a.session.started_at == session) else { return true };
    if active.session.target == VANILLA_TARGET {
        return true;
    }
    let (Ok(inst), Some(game)) = (state.store.load(&active.session.target), state.game_version()) else { return true };
    if mod_fit::ensure_settled(&state, &inst, Game::Exactly(&game)).is_err() {
        return false;
    }
    // The All mods row says which Hytale it's for.
    world_mods::write_row(&state, &inst, Some(&game));
    true
}

/// When it can't: rather than start the game, end the session and have the UI launch again. That
/// gets newer mods, or asks the player what to do.
fn start_over(app: &AppHandle, session: u64, window: LauncherWindow, tucked: Option<Tucked>) {
    let Some(active) = app.state::<AppState>().active_session().filter(|a| a.session.started_at == session) else {
        return;
    };
    tracing::info!("some mods of {} aren't made for the Hytale that's installed now", active.session.target);
    close(window, tucked);
    let deadline = Instant::now() + Duration::from_secs(10);
    while !watcher::end(app, session) {
        if Instant::now() > deadline {
            return;
        }
        thread::sleep(Duration::from_millis(500));
    }
    let _ = app.emit("launch-again", active.session.target);
}

/// Close the official launcher and start it again out of sight, on its home screen.
fn restart(window: LauncherWindow, tucked: Option<Tucked>, path: &Path) {
    if !close(window, tucked) {
        return;
    }
    if let Err(err) = official_launcher::spawn_hidden(path) {
        tracing::warn!("could not start the Hytale Launcher again: {err}");
    }
}

/// The assist state of the session that started at `session`, while it's the active one.
pub fn assist_of(app: &AppHandle, session: u64) -> Option<Assist> {
    let state = app.state::<AppState>();
    let guard = state.session.lock().expect("session lock");
    guard.as_ref().filter(|a| a.session.started_at == session).map(|a| a.assist)
}

/// Change the assist state of session `session` and tell the UI.
pub fn set_assist(app: &AppHandle, session: u64, assist: Assist) {
    let state = app.state::<AppState>();
    let view = {
        let mut guard = state.session.lock().expect("session lock");
        match guard.as_mut() {
            Some(a) if a.session.started_at == session && a.assist != assist => {
                a.assist = assist;
                Some(SessionView::from(&*a))
            }
            _ => None,
        }
    };
    if let Some(view) = view {
        let _ = app.emit("launch-state", LaunchStateEvent { session: Some(view), restored: None });
    }
}
