//! Background watcher: follows the official launcher and the game during a launch session, and
//! puts the player's own folders back when the game has exited.

use std::time::Duration;

use infinite_core::fsutil::now_unix;
use infinite_core::hytale::{self, ProcessStatus};
use infinite_core::launch::{self, LaunchPhase, VANILLA_TARGET};
use tauri::{AppHandle, Emitter, Manager};

use crate::commands::{LaunchStateEvent, SessionView};
use crate::state::{ActiveSession, AppState, Assist};

const POLL_INTERVAL: Duration = Duration::from_secs(2);

/// On startup, pick up a session left by a previous run: keep watching it if Hytale is still
/// open, otherwise put things back right away.
pub fn recover(state: &AppState) {
    // A run that was driving the official launcher may have ended with it out of sight.
    #[cfg(windows)]
    if let Some(w) = infinite_core::official_launcher::LauncherWindow::find()
        && w.is_out_of_sight()
    {
        w.bring_out(None);
    }
    let Some(session) = launch::load_session(&state.paths) else { return };
    let processes = hytale::process_status();
    if !processes.launcher_running && !processes.game_running {
        match launch::finish(&state.paths, &session) {
            Ok(_) => return,
            // Watched like any session, so it's tried again shortly.
            Err(err) => tracing::warn!("could not put the player's own folders back yet: {err}"),
        }
    }
    let phase = if processes.game_running { LaunchPhase::Playing } else { LaunchPhase::WaitingForPlay };
    *state.session.lock().expect("session lock") = Some(ActiveSession { session, phase, assist: Assist::Off });
}

fn touch_last_played(state: &AppState, target: &str) {
    if target == VANILLA_TARGET {
        return;
    }
    if let Ok(mut inst) = state.store.load(target) {
        inst.last_played = Some(now_unix());
        let _ = state.store.save(&inst);
    }
}

/// End the session that started at `session`: put the player's own folders back and tell the UI.
/// Returns whether it's over; it isn't while a file in those folders is still in use, say.
pub fn end(app: &AppHandle, session: u64) -> bool {
    let state = app.state::<AppState>();
    let outcome = {
        let mut guard = state.session.lock().expect("session lock");
        let Some(active) = guard.as_ref().filter(|a| a.session.started_at == session) else { return true };
        match launch::finish(&state.paths, &active.session) {
            Ok(outcome) => {
                *guard = None;
                outcome
            }
            Err(err) => {
                tracing::warn!("could not put the player's own folders back yet: {err}");
                return false;
            }
        }
    };
    let _ = app.emit("launch-state", LaunchStateEvent { session: None, restored: Some(outcome) });
    if let Some(w) = app.get_webview_window("main")
        && w.is_minimized().unwrap_or(false)
    {
        let _ = w.unminimize();
    }
    true
}

pub fn spawn(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let mut last_processes: Option<ProcessStatus> = None;
        loop {
            tokio::time::sleep(POLL_INTERVAL).await;
            let Ok(processes) = tokio::task::spawn_blocking(hytale::process_status).await else { continue };
            if last_processes != Some(processes) {
                let _ = app.emit("processes", processes);
                last_processes = Some(processes);
            }

            let state = app.state::<AppState>();
            let Some(mut active) = state.active_session() else { continue };
            let previous_phase = active.phase;
            let (phase, changed) = launch::poll(&mut active.session, processes);

            if phase == LaunchPhase::Finished {
                // If it can't end yet, the session stays, so this is tried again.
                end(&app, active.session.started_at);
                continue;
            }

            if phase == LaunchPhase::Playing && previous_phase != LaunchPhase::Playing {
                touch_last_played(&state, &active.session.target);
            }
            if changed {
                let _ = launch::save_session(&state.paths, &active.session);
            }
            active.phase = phase;
            {
                let mut guard = state.session.lock().expect("session lock");
                // Only update if the session wasn't ended meanwhile (e.g. manual restore), and
                // leave the assist state to the autoplay thread.
                match guard.as_mut() {
                    Some(cur) if cur.session.started_at == active.session.started_at => {
                        cur.session = active.session.clone();
                        cur.phase = phase;
                        active.assist = cur.assist;
                    }
                    _ => continue,
                }
            }
            if phase != previous_phase {
                let _ = app.emit(
                    "launch-state",
                    LaunchStateEvent { session: Some(SessionView::from(&active)), restored: None },
                );
            }
        }
    });
}
