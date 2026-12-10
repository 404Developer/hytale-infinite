//! Before an instance plays: are its mods made for the Hytale that's installed (see
//! `infinite_core::mod_fit`)?
//!
//! When Hytale has moved on from them, the launcher first gets the newest version of the
//! instance's pack. What to do about mods that still don't fit is up to the player: the launch
//! stops with the error `modsDontFit` and the UI asks. Mods they leave out stay off in the
//! instance's worlds until they fit (`world_mods.rs`).
//!
//! The official launcher may update Hytale on the way to starting it, so `autoplay.rs` makes sure
//! again right before it presses PLAY.

use std::collections::BTreeSet;
use std::time::Duration;

use infinite_core::fsutil::hash_file;
use infinite_core::instance::{Instance, ModOrigin, PackOrigin};
use infinite_core::mod_fit::{self, Game, Misfit, MisfitChoice, PlayMisfits};
use serde::Serialize;
use tauri::{AppHandle, State};

use crate::commands::{self, ensure_not_playing};
use crate::state::{AppState, CmdError, CmdResult};

/// How long to look for a newer version of the pack before playing without one.
const LOOK_TIMEOUT: Duration = Duration::from_secs(10);

/// How an instance's mods fit the installed Hytale.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModFit {
    /// The installed Hytale, if its version is known.
    pub game: Option<String>,
    /// The instance's mods that don't fit it.
    pub misfits: Vec<Misfit>,
    /// What the player chose to do about them, if they did.
    pub play: Option<PlayMisfits>,
}

impl ModFit {
    fn of(state: &AppState, inst: &Instance) -> Self {
        let Some(game) = state.game_version() else {
            return Self { game: None, misfits: Vec::new(), play: None };
        };
        let misfits = mod_fit::check(&state.store, inst, Game::Exactly(&game));
        let play = inst.misfit_choice.as_ref().filter(|c| c.covers(&game, &misfits)).map(|c| c.play);
        Self { game: Some(game), misfits, play }
    }
}

#[tauri::command]
pub async fn get_mod_fit(state: State<'_, AppState>, id: String) -> CmdResult<ModFit> {
    Ok(ModFit::of(&state, &state.store.load(&id)?))
}

/// Choose whether an instance plays with its mods that don't fit the installed Hytale.
#[tauri::command]
pub async fn play_misfits(state: State<'_, AppState>, id: String, play: PlayMisfits) -> CmdResult<ModFit> {
    ensure_not_playing(&state, &id)?;
    let _guard = state.begin_op(&id)?;
    let mut inst = state.store.load(&id)?;
    let fit = ModFit::of(&state, &inst);
    if let Some(game) = &fit.game {
        inst.misfit_choice = Some(MisfitChoice::new(game, &fit.misfits, play));
        state.store.save(&inst)?;
    }
    Ok(ModFit::of(&state, &inst))
}

/// The Hytale about to run. `up_to_date`: the official launcher has updated it already.
pub fn about_to_run(version: &str, up_to_date: bool) -> Game<'_> {
    if up_to_date { Game::Exactly(version) } else { Game::AtLeast(version) }
}

/// Before an instance is launched: if some of its mods don't fit, get the newest version of its
/// pack, which may have ones that do.
pub async fn get_newer(app: &AppHandle, state: &AppState, id: &str, up_to_date: bool) {
    let (Ok(inst), Some(version)) = (state.store.load(id), state.game_version()) else { return };
    let misfits = mod_fit::check(&state.store, &inst, about_to_run(&version, up_to_date));
    let in_pack = |m: &Misfit| inst.mods.iter().any(|x| m.key.as_ref() == Some(&x.key) && x.origin == ModOrigin::Pack);
    if !misfits.iter().any(in_pack) || changed_by_hand(state, &inst) {
        return;
    }
    let update = match tokio::time::timeout(LOOK_TIMEOUT, commands::find_pack_updates(state)).await {
        Ok(Ok(updates)) => updates.into_iter().find(|u| u.instance_id == inst.id),
        Ok(Err(e)) => {
            tracing::warn!("couldn't look for mods made for Hytale {version}: {}", e.message);
            None
        }
        Err(_) => {
            tracing::warn!("looking for mods made for Hytale {version} took too long");
            None
        }
    };
    let Some(update) = update else { return };
    tracing::info!("getting {} {} for Hytale {version}", update.pack_id, update.latest);
    let origin = Some(PackOrigin::Url { url: update.url });
    if let Err(e) = commands::update_instance(app, state, id, origin, update.sha256).await {
        tracing::warn!("couldn't update the pack: {}", e.message);
    }
}

/// Whether one of the pack's mods isn't the file the launcher installed. Someone is working on it,
/// so the launcher doesn't replace it unasked.
fn changed_by_hand(state: &AppState, inst: &Instance) -> bool {
    inst.mods.iter().filter(|m| m.origin == ModOrigin::Pack).any(|m| {
        let file = state.store.mod_file_path(&inst.id, m);
        m.sha1.as_ref().is_some_and(|installed| hash_file(&file).is_ok_and(|now| now.sha1 != *installed))
    })
}

/// An error for the UI if the player has to choose what to do about mods that don't fit.
pub fn ensure_settled(state: &AppState, inst: &Instance, game: Game) -> CmdResult<()> {
    let misfits = mod_fit::check(&state.store, inst, game);
    if mod_fit::is_settled(inst, game.version(), &misfits) {
        return Ok(());
    }
    let names: Vec<&str> = misfits.iter().map(|m| m.name.as_str()).collect();
    Err(CmdError {
        code: "modsDontFit".into(),
        message: format!("These mods aren't made for Hytale {}: {}", game.version(), names.join(", ")),
    })
}

/// The instance's mods, by Hytale id, that the player leaves out of its worlds until they fit.
pub fn left_out(state: &AppState, inst: &Instance) -> BTreeSet<String> {
    let Some(game) = state.game_version() else { return BTreeSet::new() };
    let misfits = mod_fit::check(&state.store, inst, Game::Exactly(&game));
    mod_fit::left_out(inst, &game, &misfits)
}
