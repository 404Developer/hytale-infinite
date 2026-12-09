//! While an instance plays: its mods are switched on in all of its worlds, including worlds made
//! during the session, so players never tick them in Hytale's world settings (see
//! `infinite_core::world_mods`).

use std::path::PathBuf;
use std::time::Duration;

use infinite_core::world_mods::{self, Keeper, ModSwitches, WorldUpdate};
use tauri::{AppHandle, Manager};

use crate::state::AppState;

/// How often to look at the worlds while the game runs: often enough to switch a new world's mods
/// on before the game's world server reads its settings, a second or so after it's made.
const LOOK_EVERY: Duration = Duration::from_millis(100);

/// The instance's worlds folder, and which mods its worlds should run.
fn switches(state: &AppState, instance: &str) -> (PathBuf, ModSwitches) {
    let saves = state.store.user_data_dir(instance).join("Saves");
    let switches = ModSwitches::from_folders(&state.store.mods_dir(instance), &state.store.disabled_dir(instance));
    (saves, switches)
}

fn report(updates: Vec<WorldUpdate>) {
    for update in updates {
        match update.result {
            Ok(true) => tracing::info!("switched the instance's mods on in world \"{}\"", update.world),
            Ok(false) => {}
            Err(e) => tracing::warn!("couldn't switch mods on in world \"{}\": {e}", update.world),
        }
    }
}

/// Switch the instance's mods on in the worlds it has now. Called before the game starts.
pub fn apply_now(state: &AppState, instance: &str) {
    let (saves, switches) = switches(state, instance);
    report(world_mods::apply_to_saves(&saves, &switches));
}

/// Keep them switched on, as worlds are made and saved, for the launch session that started at
/// `session`.
pub fn spawn(app: AppHandle, session: u64, instance: String) {
    std::thread::spawn(move || {
        let (saves, switches) = switches(&app.state::<AppState>(), &instance);
        let mut keeper = Keeper::new(saves, switches);
        while app.state::<AppState>().active_session().is_some_and(|a| a.session.started_at == session) {
            report(keeper.check());
            std::thread::sleep(LOOK_EVERY);
        }
    });
}
