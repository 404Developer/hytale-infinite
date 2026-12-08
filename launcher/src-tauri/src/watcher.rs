//! Background watcher: follows the official launcher / game processes during a launch session
//! and restores the official launcher's settings when everything has closed.

use std::time::Duration;

use infinite_core::fsutil::now_unix;
use infinite_core::hytale::{self, ProcessStatus};
use infinite_core::launch::{self, LaunchPhase, VANILLA_TARGET};
use tauri::{AppHandle, Emitter, Manager};

use crate::commands::{LaunchStateEvent, SessionView};
use crate::state::{ActiveSession, AppState};

const POLL_INTERVAL: Duration = Duration::from_secs(2);

/// On startup, pick up a session left by a previous run: keep watching it if Hytale is still
/// open, otherwise restore right away.
pub fn recover(state: &AppState) {
    let Some(session) = launch::load_session(&state.paths) else { return };
    let processes = hytale::process_status();
    if processes.launcher_running || processes.game_running {
        let phase = if processes.game_running { LaunchPhase::Playing } else { LaunchPhase::WaitingForPlay };
        *state.session.lock().expect("session lock") = Some(ActiveSession { session, phase });
    } else if let Err(err) = launch::finish(&state.paths, &session) {
        tracing::error!("could not restore the official launcher's settings: {err}");
    }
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
                let outcome = match launch::finish(&state.paths, &active.session) {
                    Ok(o) => Some(o),
                    Err(err) => {
                        tracing::error!("could not restore the official launcher's settings: {err}");
                        None
                    }
                };
                {
                    let mut guard = state.session.lock().expect("session lock");
                    if guard.as_ref().is_some_and(|s| s.session.started_at == active.session.started_at) {
                        *guard = None;
                    }
                }
                let _ = app.emit("launch-state", LaunchStateEvent { session: None, restored: outcome });
                if let Some(w) = app.get_webview_window("main")
                    && w.is_minimized().unwrap_or(false)
                {
                    let _ = w.unminimize();
                }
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
                // Only update if the session wasn't ended meanwhile (e.g. manual restore).
                if guard.as_ref().is_some_and(|s| s.session.started_at == active.session.started_at) {
                    *guard = Some(active.clone());
                } else {
                    continue;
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
