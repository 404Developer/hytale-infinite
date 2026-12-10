//! Switching an instance's mods on in its worlds, while each world keeps the player's own choices.
//!
//! Hytale runs single-player worlds with every mod off unless the world's own `config.json` (in its
//! save folder) turns it on:
//!
//! ```json
//! "Mods": { "Infinite:Kinetic": { "Enabled": true } }
//! ```
//!
//! An instance's mods are its pack, so they should run without being ticked, and players should
//! still be able to turn one off in a world's Mods settings. The launcher keeps a record of what it
//! has set up in each world ([`RECORD_FILE`], in the instance's folder) and follows these rules:
//!
//! 1. **A new world gets every mod.** Hytale's create screen starts every box off, so a new world
//!    with none of the mods on gets them all. One with some on was picked by the player, and keeps
//!    that pick. (Ticking the All mods row, [`crate::all_mods`], ticks them all, so a player who
//!    wants most of them ticks it and unticks the rest.)
//! 2. **Then the world's choices are the player's.** A mod they turn off there stays off.
//! 3. **A mod new to the instance** (from a pack update, or added by the player) comes on in every
//!    world.
//! 4. **A mod turned off in the launcher, or removed,** goes off in the worlds that have it on, so
//!    none waits for a mod that isn't there, and comes back on in those worlds when it returns.
//! 5. **A mod that isn't made for the installed Hytale,** and that the player chose to leave out
//!    until it is ([`crate::mod_fit`]), goes off in every world, and comes on again when it fits:
//!    everywhere but where the player had turned it off themselves.
//! 6. **The All mods row runs only with all of its mods.** With one of them off, Hytale's server
//!    wouldn't start, so the row goes off in such a world (Hytale's screens do the same).
//!
//! The rules run on every world before the game starts ([`Keeper::apply_all`]), and while it runs on
//! each world whose settings change ([`Keeper::check`]). Nothing else in `config.json` changes.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::all_mods;
use crate::error::{Error, IoContext, Result};
use crate::fsutil::{atomic_write, read_json, write_json_pretty};
use crate::modfile;

/// A world save's server settings, where Hytale keeps which mods the world runs.
pub const WORLD_CONFIG: &str = "config.json";
/// In an instance's folder: what the launcher has set up in each of the instance's worlds.
pub const RECORD_FILE: &str = "world-mods.json";
const RECORD_FORMAT_VERSION: u32 = 1;
const MODS_KEY: &str = "Mods";
const ENABLED_KEY: &str = "Enabled";

/// The mods an instance runs (`on`), the ones turned off in the launcher (`off`) and the ones left
/// out until they fit the installed Hytale (`waiting`), by Hytale id (`Group:Name`). The All mods
/// row is none of these.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ModSwitches {
    pub on: BTreeSet<String>,
    pub off: BTreeSet<String>,
    pub waiting: BTreeSet<String>,
    /// The instance has the All mods row ([`crate::all_mods`]).
    pub all_mods_row: bool,
}

impl ModSwitches {
    /// The mods in an instance's `Mods` folder are on; those it keeps in its disabled-mods folder
    /// are off, unless another file with the same id is on.
    pub fn from_folders(mods_dir: &Path, disabled_dir: &Path) -> Self {
        let on = ids_in(mods_dir);
        let off = ids_in(disabled_dir).into_iter().filter(|id| !on.contains(id)).collect();
        Self { on, off, waiting: BTreeSet::new(), all_mods_row: all_mods::is_installed(mods_dir) }
    }

    /// The same, with `mods` left out of the worlds until they fit the installed Hytale.
    pub fn leaving_out(mut self, mods: &BTreeSet<String>) -> Self {
        let (waiting, on) = std::mem::take(&mut self.on).into_iter().partition(|id| mods.contains(id));
        Self { on, waiting, ..self }
    }

    pub fn is_empty(&self) -> bool {
        self.on.is_empty() && self.off.is_empty() && self.waiting.is_empty()
    }
}

/// The Hytale ids (`Group:Name`) of the mods in a folder: plugin jars, asset packs and unpacked
/// mods, but not the All mods row. Files without a manifest that names a group are skipped, since
/// Hytale ids need one.
pub fn ids_in(dir: &Path) -> BTreeSet<String> {
    let Ok(entries) = fs::read_dir(dir) else { return BTreeSet::new() };
    entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| !p.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.')))
        .filter(|p| !all_mods::is_row(p))
        .filter(|p| modfile::is_mod_candidate(p))
        .filter_map(|p| modfile::read_metadata(&p))
        .filter(|m| m.group.is_some())
        .filter_map(|m| m.hytale_id())
        .collect()
}

/// What the launcher has set up in one world.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorldState {
    /// The mods set up in this world. Whether they run here is the player's choice from then on.
    #[serde(default)]
    pub set_up: BTreeSet<String>,
    /// Mods switched off here because they left the instance. They come back on when they return.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub parked: BTreeSet<String>,
}

/// What the launcher has set up in an instance's worlds, by world folder name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Record {
    pub format_version: u32,
    #[serde(default)]
    pub worlds: BTreeMap<String, WorldState>,
}

impl Default for Record {
    fn default() -> Self {
        Self { format_version: RECORD_FORMAT_VERSION, worlds: BTreeMap::new() }
    }
}

impl Record {
    /// The record at `path`. Without one (or one that can't be read) every world is new to the
    /// launcher, which keeps the pick of any world that has a mod on.
    pub fn load(path: &Path) -> Self {
        read_json(path).unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        write_json_pretty(path, self)
    }

    /// Forget the worlds whose folders are gone, so a new world with the same name counts as new.
    /// Returns whether any were forgotten.
    fn forget_deleted(&mut self, saves: &Path) -> bool {
        let before = self.worlds.len();
        self.worlds.retain(
            |name, _| !matches!(fs::symlink_metadata(saves.join(name)), Err(e) if e.kind() == ErrorKind::NotFound),
        );
        self.worlds.len() != before
    }
}

fn is_on(mods: &Map<String, Value>, id: &str) -> bool {
    mods.get(id).and_then(|entry| entry.get(ENABLED_KEY)).and_then(Value::as_bool) == Some(true)
}

/// Switch a mod on or off in a world's `Mods` settings. Returns whether that changed anything.
fn set_enabled(mods: &mut Map<String, Value>, id: &str, on: bool) -> bool {
    let entry = mods.entry(id.to_string()).or_insert_with(|| Value::Object(Map::new()));
    if !entry.is_object() {
        *entry = Value::Object(Map::new());
    }
    let entry = entry.as_object_mut().expect("just made an object");
    if entry.get(ENABLED_KEY).and_then(Value::as_bool) == Some(on) {
        return false;
    }
    entry.insert(ENABLED_KEY.into(), Value::Bool(on));
    true
}

/// The rules (see the module docs) for one world's `Mods` settings. `state` is `None` for a world
/// the launcher hasn't set up yet. Returns whether the settings changed.
fn apply_rules(mods: &mut Map<String, Value>, switches: &ModSwitches, state: &mut Option<WorldState>) -> bool {
    let mut changed = false;
    if state.is_none() {
        // 1. A new world: with none of the mods on, it gets them all; with some, that's a pick.
        if !switches.on.iter().any(|id| is_on(mods, id)) {
            for id in &switches.on {
                changed |= set_enabled(mods, id, true);
            }
        }
        *state = Some(WorldState { set_up: switches.on.union(&switches.off).cloned().collect(), ..Default::default() });
    }
    let state = state.as_mut().expect("just set");
    // 4. Back in the instance: on again where the launcher switched it off.
    for id in state.parked.intersection(&switches.on).cloned().collect::<Vec<_>>() {
        changed |= set_enabled(mods, &id, true);
        state.parked.remove(&id);
    }
    // 3. New to this world: on.
    for id in switches.on.difference(&state.set_up).cloned().collect::<Vec<_>>() {
        changed |= set_enabled(mods, &id, true);
        state.set_up.insert(id);
    }
    // 4. No longer in the instance: off where it's on, so the world doesn't wait for it.
    // 5. Left out until it fits Hytale: the same. One the world hasn't got yet isn't set up here
    //    until then, so it's new to this world when it fits, and comes on by rule 3.
    let gone = state.set_up.difference(&switches.on).chain(&switches.waiting);
    for id in gone.cloned().collect::<BTreeSet<_>>() {
        if is_on(mods, &id) {
            changed |= set_enabled(mods, &id, false);
            state.parked.insert(id);
        }
    }
    // 6. The All mods row only with every one of its mods, and only where the instance has it.
    if is_on(mods, all_mods::ID) && !(switches.all_mods_row && switches.on.iter().all(|id| is_on(mods, id))) {
        changed |= set_enabled(mods, all_mods::ID, false);
    }
    changed
}

/// Apply the rules to one world's `config.json`. `state` is the record's entry for the world
/// (`None` if it has none), and is updated only once the world's settings are saved. Returns
/// whether the settings changed: the file is only written when they did.
pub fn update_world(config: &Path, switches: &ModSwitches, state: &mut Option<WorldState>) -> Result<bool> {
    let bytes = fs::read(config).at(config)?;
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&bytes);
    let mut root: Value =
        serde_json::from_slice(bytes).map_err(|source| Error::JsonFile { path: config.to_path_buf(), source })?;
    let Some(settings) = root.as_object_mut() else {
        return Err(Error::other(format!("{} is not a settings object", config.display())));
    };
    let mods = settings.entry(MODS_KEY).or_insert_with(|| Value::Object(Map::new()));
    if !mods.is_object() {
        *mods = Value::Object(Map::new());
    }
    let mods = mods.as_object_mut().expect("just made an object");

    let mut next = state.clone();
    let changed = apply_rules(mods, switches, &mut next);
    if changed {
        // Hytale's server writes these files with two-space indents, as serde_json's pretty printer does.
        atomic_write(config, &serde_json::to_vec_pretty(&root)?)?;
    }
    *state = next;
    Ok(changed)
}

/// One world's outcome.
#[derive(Debug)]
pub struct WorldUpdate {
    /// The world's folder name.
    pub world: String,
    /// Whether its settings changed, or why they couldn't.
    pub result: Result<bool>,
}

/// What a pass over an instance's worlds did.
#[derive(Debug, Default)]
pub struct Report {
    /// The worlds whose settings changed, or couldn't be read or written.
    pub worlds: Vec<WorldUpdate>,
    /// Why the record couldn't be saved, if it couldn't (it is tried again on the next pass).
    pub record_error: Option<Error>,
}

/// The worlds in a `Saves` folder: each subfolder with a `config.json`, by folder name.
fn world_configs(saves: &Path) -> Vec<(String, PathBuf)> {
    let Ok(entries) = fs::read_dir(saves) else { return Vec::new() };
    let mut worlds: Vec<(String, PathBuf)> = entries
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|e| {
            let config = e.path().join(WORLD_CONFIG);
            config.is_file().then(|| (e.file_name().to_string_lossy().into_owned(), config))
        })
        .collect();
    worlds.sort();
    worlds
}

/// When a file was last written, and its size: to see whether it changed since.
type Stamp = (Option<SystemTime>, u64);

fn stamp(path: &Path) -> Option<Stamp> {
    fs::metadata(path).ok().map(|m| (m.modified().ok(), m.len()))
}

/// Applies the rules to an instance's worlds, keeping the record up to date: on all of them before
/// the game starts ([`Keeper::apply_all`]), then while it runs on each world whose settings change
/// ([`Keeper::check`]): a world just made, or the player's choices saved in one.
pub struct Keeper {
    saves: PathBuf,
    record_path: PathBuf,
    switches: ModSwitches,
    record: Record,
    /// The record has changes that aren't saved yet.
    unsaved: bool,
    /// Each world's `config.json` as it was after the last look.
    stamps: HashMap<PathBuf, Stamp>,
}

impl Keeper {
    /// For the worlds in `saves`, with the record at `record_path`.
    pub fn new(saves: PathBuf, record_path: PathBuf, switches: ModSwitches) -> Self {
        let record = Record::load(&record_path);
        Self { saves, record_path, switches, record, unsaved: false, stamps: HashMap::new() }
    }

    /// Apply the rules to every world.
    pub fn apply_all(&mut self) -> Report {
        self.pass(true)
    }

    /// Apply the rules to the worlds whose settings changed since the last look.
    pub fn check(&mut self) -> Report {
        self.pass(false)
    }

    fn pass(&mut self, every_world: bool) -> Report {
        let mut report = Report::default();
        if self.switches.is_empty() {
            return report;
        }
        self.unsaved |= self.record.forget_deleted(&self.saves);
        for (world, config) in world_configs(&self.saves) {
            let Some(before) = stamp(&config) else { continue };
            if !every_world && self.stamps.get(&config) == Some(&before) {
                continue;
            }
            let mut state = self.record.worlds.get(&world).cloned();
            let result = update_world(&config, &self.switches, &mut state);
            // A file the game is still writing doesn't parse: it changes again when it's done, and
            // is looked at then.
            if let Some(after) = stamp(&config) {
                self.stamps.insert(config, after);
            }
            if let Some(state) = state
                && self.record.worlds.get(&world) != Some(&state)
            {
                self.record.worlds.insert(world.clone(), state);
                self.unsaved = true;
            }
            if !matches!(result, Ok(false)) {
                report.worlds.push(WorldUpdate { world, result });
            }
        }
        if self.unsaved {
            match self.record.save(&self.record_path) {
                Ok(()) => self.unsaved = false,
                Err(e) => report.record_error = Some(e),
            }
        }
        report
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::io::Write;

    const API: &str = "Infinite:API";
    const KINETIC: &str = "Infinite:Kinetic";
    const CIRCUITRY: &str = "Infinite:Circuitry";

    fn switches(on: &[&str], off: &[&str]) -> ModSwitches {
        ModSwitches {
            on: on.iter().map(|s| s.to_string()).collect(),
            off: off.iter().map(|s| s.to_string()).collect(),
            ..Default::default()
        }
    }

    fn with_row(mut switches: ModSwitches) -> ModSwitches {
        switches.all_mods_row = true;
        switches
    }

    #[test]
    fn the_all_mods_row_runs_only_with_all_of_its_mods() {
        let dir = tempfile::tempdir().unwrap();
        let mods = with_row(switches(&[API, KINETIC], &[]));
        let set_up = Some(WorldState { set_up: set(&[API, KINETIC]), ..Default::default() });

        // Ticked with every mod: left alone.
        let all = json!({ API: { "Enabled": true }, KINETIC: { "Enabled": true }, all_mods::ID: { "Enabled": true } });
        let config = world(dir.path(), "All", all);
        assert!(!update_world(&config, &mods, &mut set_up.clone()).unwrap());

        // One of its mods unticked (outside Hytale's screens, which untick the row too): off.
        let one_off =
            json!({ API: { "Enabled": true }, KINETIC: { "Enabled": false }, all_mods::ID: { "Enabled": true } });
        let config = world(dir.path(), "OneOff", one_off);
        assert!(update_world(&config, &mods, &mut set_up.clone()).unwrap());
        assert_eq!(enabled(&config, all_mods::ID), Some(false));
        assert_eq!(enabled(&config, KINETIC), Some(false), "the player's choice stays");

        // Never added where it isn't on, and off where the instance has no row any more.
        let config = world(dir.path(), "None", json!({ API: { "Enabled": true }, KINETIC: { "Enabled": true } }));
        assert!(!update_world(&config, &mods, &mut set_up.clone()).unwrap());
        assert_eq!(enabled(&config, all_mods::ID), None);
        let config = world(dir.path(), "Gone", json!({ API: { "Enabled": true }, all_mods::ID: { "Enabled": true } }));
        assert!(update_world(&config, &switches(&[API], &[]), &mut None).unwrap());
        assert_eq!(enabled(&config, all_mods::ID), Some(false));
    }

    #[test]
    fn a_new_world_with_only_the_row_ticked_gets_every_mod() {
        let dir = tempfile::tempdir().unwrap();
        // The row is no pick of its own: ticking it means every mod.
        let config = world(dir.path(), "Row", json!({ API: { "Enabled": false }, all_mods::ID: { "Enabled": true } }));
        let mut state = None;
        assert!(update_world(&config, &with_row(switches(&[API, KINETIC], &[])), &mut state).unwrap());
        assert_eq!(enabled(&config, API), Some(true));
        assert_eq!(enabled(&config, KINETIC), Some(true));
        assert_eq!(enabled(&config, all_mods::ID), Some(true));
        assert_eq!(state.unwrap().set_up, set(&[API, KINETIC]), "the row isn't one of the mods");
    }

    fn set(ids: &[&str]) -> BTreeSet<String> {
        ids.iter().map(|s| s.to_string()).collect()
    }

    /// A world config as Hytale writes it: settings in a fixed order, the mods' boxes included.
    fn world(saves: &Path, name: &str, mods: Value) -> PathBuf {
        let folder = saves.join(name);
        fs::create_dir_all(&folder).unwrap();
        let config = folder.join(WORLD_CONFIG);
        let value = json!({ "Version": 4, "ServerName": "Hytale Server", "Mods": mods, "MaxPlayers": 100 });
        fs::write(&config, serde_json::to_vec_pretty(&value).unwrap()).unwrap();
        config
    }

    fn read(config: &Path) -> Value {
        serde_json::from_slice(&fs::read(config).unwrap()).unwrap()
    }

    fn enabled(config: &Path, id: &str) -> Option<bool> {
        read(config)["Mods"][id]["Enabled"].as_bool()
    }

    #[test]
    fn a_new_world_gets_every_mod_on() {
        let dir = tempfile::tempdir().unwrap();
        // Hytale's create screen: every box off. Another mod's choice is there too.
        let config = world(dir.path(), "New", json!({ API: { "Enabled": false }, "Other:Thing": { "Enabled": true } }));
        let mut state = None;
        assert!(update_world(&config, &switches(&[API, KINETIC], &[CIRCUITRY]), &mut state).unwrap());

        assert_eq!(enabled(&config, API), Some(true));
        assert_eq!(enabled(&config, KINETIC), Some(true));
        assert_eq!(enabled(&config, CIRCUITRY), None, "a mod turned off in the launcher isn't added");
        assert_eq!(enabled(&config, "Other:Thing"), Some(true), "other mods' choices stay");
        let v = read(&config);
        let keys: Vec<&String> = v.as_object().unwrap().keys().collect();
        assert_eq!(keys, ["Version", "ServerName", "Mods", "MaxPlayers"], "the order is kept");
        assert_eq!(state.as_ref().unwrap().set_up, set(&[API, CIRCUITRY, KINETIC]));

        // Already right: nothing is written.
        let written = fs::metadata(&config).unwrap().modified().unwrap();
        assert!(!update_world(&config, &switches(&[API, KINETIC], &[CIRCUITRY]), &mut state).unwrap());
        assert_eq!(fs::metadata(&config).unwrap().modified().unwrap(), written);
    }

    #[test]
    fn a_new_world_with_some_mods_ticked_keeps_that_pick() {
        let dir = tempfile::tempdir().unwrap();
        let config = world(dir.path(), "Picked", json!({ API: { "Enabled": true }, KINETIC: { "Enabled": false } }));
        let mut state = None;
        assert!(!update_world(&config, &switches(&[API, KINETIC, CIRCUITRY], &[]), &mut state).unwrap());
        assert_eq!(enabled(&config, KINETIC), Some(false));
        assert_eq!(enabled(&config, CIRCUITRY), None);
        assert_eq!(state.unwrap().set_up, set(&[API, CIRCUITRY, KINETIC]), "all of them are the player's now");
    }

    #[test]
    fn the_players_choices_stick() {
        let dir = tempfile::tempdir().unwrap();
        let config = world(dir.path(), "W", json!({ API: { "Enabled": true }, KINETIC: { "Enabled": false } }));
        let mut state = Some(WorldState { set_up: set(&[API, KINETIC]), ..Default::default() });
        assert!(!update_world(&config, &switches(&[API, KINETIC], &[]), &mut state).unwrap());
        assert_eq!(enabled(&config, KINETIC), Some(false));
    }

    #[test]
    fn a_mod_new_to_the_instance_comes_on() {
        let dir = tempfile::tempdir().unwrap();
        // The player turned the API off here; Kinetic arrives with a pack update.
        let config = world(dir.path(), "W", json!({ API: { "Enabled": false } }));
        let mut state = Some(WorldState { set_up: set(&[API]), ..Default::default() });
        assert!(update_world(&config, &switches(&[API, KINETIC], &[]), &mut state).unwrap());
        assert_eq!(enabled(&config, KINETIC), Some(true));
        assert_eq!(enabled(&config, API), Some(false), "the player's choice stays");
        assert_eq!(state.unwrap().set_up, set(&[API, KINETIC]));
    }

    #[test]
    fn mods_that_leave_go_off_and_come_back() {
        let dir = tempfile::tempdir().unwrap();
        let config = world(
            dir.path(),
            "W",
            json!({ API: { "Enabled": true }, KINETIC: { "Enabled": true }, CIRCUITRY: { "Enabled": false } }),
        );
        let mut state = Some(WorldState { set_up: set(&[API, KINETIC, CIRCUITRY]), ..Default::default() });

        // Kinetic is turned off in the launcher and Circuitry is removed from the pack.
        assert!(update_world(&config, &switches(&[API], &[KINETIC]), &mut state).unwrap());
        assert_eq!(enabled(&config, KINETIC), Some(false));
        assert_eq!(enabled(&config, CIRCUITRY), Some(false));
        assert_eq!(state.as_ref().unwrap().parked, set(&[KINETIC]), "Circuitry was off here already");

        // Both come back: Kinetic is on again here, and Circuitry stays as the player had it.
        assert!(update_world(&config, &switches(&[API, KINETIC, CIRCUITRY], &[]), &mut state).unwrap());
        assert_eq!(enabled(&config, KINETIC), Some(true));
        assert_eq!(enabled(&config, CIRCUITRY), Some(false));
        assert!(state.unwrap().parked.is_empty());
    }

    #[test]
    fn mods_that_do_not_fit_hytale_wait_until_they_do() {
        let dir = tempfile::tempdir().unwrap();
        let saves = dir.path().join("Saves");
        let record = dir.path().join(RECORD_FILE);
        let every = switches(&[API, KINETIC, CIRCUITRY], &[]);
        let keeper = |switches: &ModSwitches| Keeper::new(saves.clone(), record.clone(), switches.clone());

        // The player turned Circuitry off in this world, after it was set up.
        let old = world(&saves, "Old", json!({}));
        assert_eq!(keeper(&every).apply_all().worlds.len(), 1);
        world(
            &saves,
            "Old",
            json!({ API: { "Enabled": true }, KINETIC: { "Enabled": true }, CIRCUITRY: { "Enabled": false } }),
        );

        // Hytale changes, and neither Kinetic nor Circuitry fits it any more.
        let some = every.clone().leaving_out(&set(&[KINETIC, CIRCUITRY, "Not:Here"]));
        assert_eq!((some.on.clone(), some.waiting.clone()), (set(&[API]), set(&[CIRCUITRY, KINETIC])));
        keeper(&some).apply_all();
        assert_eq!(enabled(&old, API), Some(true));
        assert_eq!(enabled(&old, KINETIC), Some(false));
        assert_eq!(enabled(&old, CIRCUITRY), Some(false));

        // Worlds made meanwhile don't get them, even ticked by hand.
        let new = world(&saves, "New", json!({ API: { "Enabled": false } }));
        let ticked = world(&saves, "Ticked", json!({ KINETIC: { "Enabled": true } }));
        keeper(&some).apply_all();
        assert_eq!((enabled(&new, API), enabled(&new, KINETIC)), (Some(true), None));
        assert_eq!((enabled(&ticked, API), enabled(&ticked, KINETIC)), (Some(true), Some(false)));

        // They're updated: on everywhere again, but where the player turned one off.
        keeper(&every).apply_all();
        assert_eq!((enabled(&old, KINETIC), enabled(&old, CIRCUITRY)), (Some(true), Some(false)));
        assert_eq!((enabled(&new, KINETIC), enabled(&new, CIRCUITRY)), (Some(true), Some(true)));
        assert_eq!((enabled(&ticked, KINETIC), enabled(&ticked, CIRCUITRY)), (Some(true), Some(true)));

        // The same when none of the mods fit.
        let none = every.clone().leaving_out(&set(&[API, KINETIC, CIRCUITRY]));
        assert!(none.on.is_empty() && !none.is_empty());
        keeper(&none).apply_all();
        for config in [&old, &new, &ticked] {
            assert_eq!((enabled(config, API), enabled(config, KINETIC)), (Some(false), Some(false)));
        }
        keeper(&every).apply_all();
        for config in [&old, &new, &ticked] {
            assert_eq!((enabled(config, API), enabled(config, KINETIC)), (Some(true), Some(true)));
        }
        assert_eq!(enabled(&old, CIRCUITRY), Some(false), "still the player's choice");
    }

    #[test]
    fn handles_worlds_without_mod_settings() {
        let dir = tempfile::tempdir().unwrap();
        let config = world(dir.path(), "Fresh", Value::Null);
        assert!(update_world(&config, &switches(&[API], &[]), &mut None).unwrap());
        assert_eq!(enabled(&config, API), Some(true));

        let bare = dir.path().join("Bare");
        fs::create_dir_all(&bare).unwrap();
        fs::write(bare.join(WORLD_CONFIG), "\u{feff}{\"Version\": 4}").unwrap();
        assert!(update_world(&bare.join(WORLD_CONFIG), &switches(&[API], &[]), &mut None).unwrap());
        assert_eq!(enabled(&bare.join(WORLD_CONFIG), API), Some(true));
    }

    #[test]
    fn unreadable_settings_are_left_untouched() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("Broken");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join(WORLD_CONFIG), b"{ half written").unwrap();
        let mut state = None;
        assert!(update_world(&folder.join(WORLD_CONFIG), &switches(&[API], &[]), &mut state).is_err());
        assert!(state.is_none(), "still new: it's set up once it can be read");
        assert_eq!(fs::read(folder.join(WORLD_CONFIG)).unwrap(), b"{ half written");
    }

    #[test]
    fn the_keeper_sets_up_new_worlds_then_leaves_them_to_the_player() {
        let dir = tempfile::tempdir().unwrap();
        let saves = dir.path().join("Saves");
        fs::create_dir_all(&saves).unwrap();
        let record = dir.path().join(RECORD_FILE);
        let mods = switches(&[API, KINETIC], &[]);
        let mut keeper = Keeper::new(saves.clone(), record.clone(), mods.clone());
        assert!(keeper.check().worlds.is_empty());

        // The player makes a world, leaving the boxes as Hytale's create screen starts them.
        let config = world(&saves, "New", json!({ API: { "Enabled": false }, KINETIC: { "Enabled": false } }));
        let report = keeper.check();
        assert_eq!(report.worlds.len(), 1);
        assert_eq!(report.worlds[0].world, "New");
        assert!(report.record_error.is_none());
        assert_eq!((enabled(&config, API), enabled(&config, KINETIC)), (Some(true), Some(true)));
        assert!(Record::load(&record).worlds.contains_key("New"));
        assert!(keeper.check().worlds.is_empty(), "nothing changed since");

        // They turn Kinetic off in the world's settings: it stays off, now and at the next launch.
        std::thread::sleep(std::time::Duration::from_millis(20));
        world(&saves, "New", json!({ API: { "Enabled": true }, KINETIC: { "Enabled": false } }));
        assert!(keeper.check().worlds.is_empty());
        let mut next_launch = Keeper::new(saves.clone(), record.clone(), mods.clone());
        assert!(next_launch.apply_all().worlds.is_empty());
        assert_eq!(enabled(&config, KINETIC), Some(false));

        // The world is deleted, and another made with its name: that one is new.
        fs::remove_dir_all(saves.join("New")).unwrap();
        assert!(next_launch.check().worlds.is_empty());
        assert!(!Record::load(&record).worlds.contains_key("New"));
        world(&saves, "New", json!({ API: { "Enabled": false } }));
        assert_eq!(next_launch.check().worlds.len(), 1);
        assert_eq!((enabled(&config, API), enabled(&config, KINETIC)), (Some(true), Some(true)));
    }

    #[test]
    fn without_mods_nothing_is_written() {
        let dir = tempfile::tempdir().unwrap();
        let saves = dir.path().join("Saves");
        let config = world(&saves, "W", json!({}));
        let record = dir.path().join(RECORD_FILE);
        assert!(Keeper::new(saves, record.clone(), ModSwitches::default()).apply_all().worlds.is_empty());
        assert!(!record.exists());
        assert_eq!(read(&config)["Mods"], json!({}));
    }

    #[test]
    fn an_unreadable_record_starts_afresh() {
        let dir = tempfile::tempdir().unwrap();
        let record = dir.path().join(RECORD_FILE);
        fs::write(&record, b"not json").unwrap();
        assert_eq!(Record::load(&record), Record::default());
        assert_eq!(Record::load(&dir.path().join("missing.json")), Record::default());
    }

    #[test]
    fn reads_mod_ids_from_a_folder() {
        let dir = tempfile::tempdir().unwrap();
        let jar = |name: &str, manifest: &str| {
            let f = fs::File::create(dir.path().join(name)).unwrap();
            let mut z = zip::ZipWriter::new(f);
            z.start_file("manifest.json", zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(manifest.as_bytes()).unwrap();
            z.finish().unwrap();
        };
        jar("Infinite-API-0.1.0.jar", r#"{"Group":"Infinite","Name":"API","Version":"0.1.0"}"#);
        jar("pack.zip", r#"{"Group":"Someone","Name":"Blocks"}"#);
        jar("nameless.jar", r#"{"Name":"NoGroup"}"#);
        fs::write(dir.path().join("readme.txt"), b"not a mod").unwrap();
        let ids: Vec<String> = ids_in(dir.path()).into_iter().collect();
        assert_eq!(ids, ["Infinite:API", "Someone:Blocks"]);

        let disabled = tempfile::tempdir().unwrap();
        fs::copy(dir.path().join("pack.zip"), disabled.path().join("pack.zip")).unwrap();
        fs::copy(dir.path().join("Infinite-API-0.1.0.jar"), disabled.path().join("old.jar")).unwrap();
        fs::remove_file(dir.path().join("pack.zip")).unwrap();
        let s = ModSwitches::from_folders(dir.path(), disabled.path());
        assert_eq!(s.on.iter().collect::<Vec<_>>(), ["Infinite:API"]);
        assert_eq!(s.off.iter().collect::<Vec<_>>(), ["Someone:Blocks"], "an id that is also on stays on");
        assert!(!s.all_mods_row);

        // The All mods row is the launcher's own: noticed, but not one of the mods.
        jar("Infinite-Kinetic-0.1.0.jar", r#"{"Group":"Infinite","Name":"Kinetic","Version":"0.1.0"}"#);
        let on = ids_in(dir.path());
        assert!(all_mods::write(dir.path(), "Pack", &on, Some("0.7.7")).unwrap());
        let s = ModSwitches::from_folders(dir.path(), disabled.path());
        assert_eq!(s.on, on);
        assert!(s.all_mods_row);
    }
}
