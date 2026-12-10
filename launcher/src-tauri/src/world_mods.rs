//! While an instance plays: its mods run in all of its worlds without being ticked, and each world
//! keeps the player's own choices (see `infinite_core::world_mods`). Its All mods row ticks them
//! all at once in Hytale's world settings (see `infinite_core::all_mods`). Mods the player leaves
//! out because they aren't made for the installed Hytale (`mod_fit.rs`) stay off.

use std::time::Duration;

use infinite_core::all_mods;
use infinite_core::instance::Instance;
use infinite_core::world_mods::{Keeper, ModSwitches, RECORD_FILE, Report};
use tauri::{AppHandle, Manager};

use crate::state::AppState;

/// How often to look at the worlds while the game runs: often enough to set up a new world before
/// Hytale's world server reads its settings, a second or so after it's made.
const LOOK_EVERY: Duration = Duration::from_millis(100);

/// Which of an instance's mods run in its worlds.
fn switches(state: &AppState, instance: &str) -> ModSwitches {
    let switches = ModSwitches::from_folders(&state.store.mods_dir(instance), &state.store.disabled_dir(instance));
    match state.store.load(instance) {
        Ok(inst) => switches.leaving_out(&crate::mod_fit::left_out(state, &inst)),
        Err(_) => switches,
    }
}

fn keeper(state: &AppState, instance: &str) -> Keeper {
    Keeper::new(
        state.store.user_data_dir(instance).join("Saves"),
        state.store.dir(instance).join(RECORD_FILE),
        switches(state, instance),
    )
}

fn log(report: Report) {
    for update in report.worlds {
        match update.result {
            Ok(true) => tracing::info!("set the instance's mods up in world \"{}\"", update.world),
            Ok(false) => {}
            Err(e) => tracing::warn!("couldn't set the instance's mods up in world \"{}\": {e}", update.world),
        }
    }
    if let Some(e) = report.record_error {
        tracing::warn!("couldn't save which mods are set up in the instance's worlds: {e}");
    }
}

/// Before the game starts: the instance's All mods row, made to match its mods, and its mods set up
/// in the worlds it has now. `game_version` is the installed game's.
pub fn apply_now(state: &AppState, inst: &Instance, game_version: Option<&str>) {
    write_row(state, inst, game_version);
    log(keeper(state, &inst.id).apply_all());
}

/// Make the instance's All mods row match its mods and the game.
pub fn write_row(state: &AppState, inst: &Instance, game_version: Option<&str>) {
    let mods = switches(state, &inst.id).on;
    if let Err(e) = all_mods::write(&state.store.mods_dir(&inst.id), &inst.name, &mods, game_version) {
        tracing::warn!("couldn't bring the instance's All mods row up to date: {e}");
    }
}

/// Keep setting them up, as worlds are made and their settings saved, for the launch session that
/// started at `session`.
pub fn spawn(app: AppHandle, session: u64, instance: String) {
    std::thread::spawn(move || {
        let mut keeper = keeper(&app.state::<AppState>(), &instance);
        while app.state::<AppState>().active_session().is_some_and(|a| a.session.started_at == session) {
            log(keeper.check());
            std::thread::sleep(LOOK_EVERY);
        }
    });
}
