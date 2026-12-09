//! Switching an instance's mods on in its worlds.
//!
//! Hytale runs single-player worlds with `--singleplayer`, which leaves every mod off unless the
//! world's own `config.json` (in its save folder) turns it on:
//!
//! ```json
//! "Mods": { "Infinite:Kinetic": { "Enabled": true } }
//! ```
//!
//! In the plain game, players tick each mod in each world's settings. An instance's mods are its
//! pack, so the launcher ticks them itself. Before the game starts, it switches the instance's
//! mods on in every world the instance has ([`apply_to_saves`]). While the game runs, it does the
//! same for worlds made meanwhile ([`Keeper`]). Mods the player turned off in the launcher are
//! switched off, so no world waits for a mod that isn't there. Nothing else in `config.json`
//! changes.

use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde_json::{Map, Value};

use crate::error::{Error, IoContext, Result};
use crate::fsutil::atomic_write;
use crate::modfile;

/// A world save's server settings, where Hytale keeps which mods the world runs.
pub const WORLD_CONFIG: &str = "config.json";
const MODS_KEY: &str = "Mods";
const ENABLED_KEY: &str = "Enabled";

/// Which mods an instance's worlds should run (`on`) and which they must not wait for (`off`),
/// by Hytale id (`Group:Name`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ModSwitches {
    pub on: BTreeSet<String>,
    pub off: BTreeSet<String>,
}

impl ModSwitches {
    /// The mods in an instance's `Mods` folder are on; those it keeps in its disabled-mods folder
    /// are off, unless another file with the same id is on.
    pub fn from_folders(mods_dir: &Path, disabled_dir: &Path) -> Self {
        let on = ids_in(mods_dir);
        let off = ids_in(disabled_dir).into_iter().filter(|id| !on.contains(id)).collect();
        Self { on, off }
    }

    pub fn is_empty(&self) -> bool {
        self.on.is_empty() && self.off.is_empty()
    }
}

/// The Hytale ids (`Group:Name`) of the mods in a folder: plugin jars, asset packs and unpacked
/// mods. Files without a manifest that names a group are skipped, since Hytale ids need one.
pub fn ids_in(dir: &Path) -> BTreeSet<String> {
    let Ok(entries) = fs::read_dir(dir) else { return BTreeSet::new() };
    entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| !p.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.')))
        .filter(|p| modfile::is_mod_candidate(p))
        .filter_map(|p| modfile::read_metadata(&p))
        .filter(|m| m.group.is_some())
        .filter_map(|m| m.hytale_id())
        .collect()
}

/// Switch mods on and off in one world's `config.json`. Returns whether the file changed: it is
/// only written when something needs switching.
pub fn apply_to_world(config: &Path, switches: &ModSwitches) -> Result<bool> {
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

    let mut changed = false;
    for id in &switches.on {
        let entry = mods.entry(id.clone()).or_insert_with(|| Value::Object(Map::new()));
        if !entry.is_object() {
            *entry = Value::Object(Map::new());
        }
        let entry = entry.as_object_mut().expect("just made an object");
        if entry.get(ENABLED_KEY).and_then(Value::as_bool) != Some(true) {
            entry.insert(ENABLED_KEY.into(), Value::Bool(true));
            changed = true;
        }
    }
    // Off is a world's default, so only mods it has switched on need switching off.
    for id in &switches.off {
        if let Some(entry) = mods.get_mut(id).and_then(Value::as_object_mut)
            && entry.get(ENABLED_KEY).and_then(Value::as_bool) == Some(true)
        {
            entry.insert(ENABLED_KEY.into(), Value::Bool(false));
            changed = true;
        }
    }

    if changed {
        // Hytale writes these files with two-space indents, as serde_json's pretty printer does.
        let out = serde_json::to_vec_pretty(&root)?;
        atomic_write(config, &out)?;
    }
    Ok(changed)
}

/// One world's outcome in [`apply_to_saves`].
#[derive(Debug)]
pub struct WorldUpdate {
    /// The world's folder name.
    pub world: String,
    /// Whether its settings changed, or why they couldn't.
    pub result: Result<bool>,
}

/// The worlds in a `Saves` folder: each subfolder with a `config.json`.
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

/// Switch mods on and off in every world in a `Saves` folder.
pub fn apply_to_saves(saves: &Path, switches: &ModSwitches) -> Vec<WorldUpdate> {
    if switches.is_empty() {
        return Vec::new();
    }
    world_configs(saves)
        .into_iter()
        .map(|(world, config)| WorldUpdate { result: apply_to_world(&config, switches), world })
        .collect()
}

/// While the game runs: keeps the mods switched on in every world of a `Saves` folder. Each
/// [`Keeper::check`] looks only at worlds whose `config.json` changed since the last look: a
/// world just made, or the game saving its own settings over ours.
pub struct Keeper {
    saves: PathBuf,
    switches: ModSwitches,
    /// Each world's `config.json` as it was after the last look: when it was written, and its size.
    seen: HashMap<PathBuf, (Option<SystemTime>, u64)>,
}

impl Keeper {
    pub fn new(saves: PathBuf, switches: ModSwitches) -> Self {
        Self { saves, switches, seen: HashMap::new() }
    }

    fn stamp(config: &Path) -> Option<(Option<SystemTime>, u64)> {
        fs::metadata(config).ok().map(|m| (m.modified().ok(), m.len()))
    }

    /// One look. Returns the worlds whose settings changed just now, and any that couldn't be read
    /// or written (each problem is reported once, until the file changes again).
    pub fn check(&mut self) -> Vec<WorldUpdate> {
        if self.switches.is_empty() {
            return Vec::new();
        }
        let mut updates = Vec::new();
        for (world, config) in world_configs(&self.saves) {
            let Some(before) = Self::stamp(&config) else { continue };
            if self.seen.get(&config) == Some(&before) {
                continue;
            }
            let result = apply_to_world(&config, &self.switches);
            // A file the game is still writing fails to parse; it changes again when it's done,
            // and is looked at then.
            if let Some(after) = Self::stamp(&config) {
                self.seen.insert(config, after);
            }
            if !matches!(result, Ok(false)) {
                updates.push(WorldUpdate { world, result });
            }
        }
        updates
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn switches(on: &[&str], off: &[&str]) -> ModSwitches {
        ModSwitches { on: on.iter().map(|s| s.to_string()).collect(), off: off.iter().map(|s| s.to_string()).collect() }
    }

    /// A world config as Hytale writes it: settings in a fixed order, other mods' choices included.
    fn world(dir: &Path, name: &str, mods: Value) -> PathBuf {
        let folder = dir.join(name);
        fs::create_dir_all(&folder).unwrap();
        let config = folder.join(WORLD_CONFIG);
        let value = serde_json::json!({
            "Version": 4,
            "ServerName": "Hytale Server",
            "Mods": mods,
            "MaxPlayers": 100,
        });
        fs::write(&config, serde_json::to_vec_pretty(&value).unwrap()).unwrap();
        config
    }

    fn read(config: &Path) -> Value {
        serde_json::from_slice(&fs::read(config).unwrap()).unwrap()
    }

    #[test]
    fn switches_mods_on_and_leaves_the_rest_alone() {
        let dir = tempfile::tempdir().unwrap();
        let config = world(
            dir.path(),
            "My World",
            serde_json::json!({
                "Other:Thing": { "Enabled": true },
                "Infinite:Kinetic": { "Enabled": false, "RequiredVersion": "^0.1.0" }
            }),
        );
        let s = switches(&["Infinite:API", "Infinite:Kinetic"], &[]);
        assert!(apply_to_world(&config, &s).unwrap());

        let v = read(&config);
        assert_eq!(v["Mods"]["Infinite:API"]["Enabled"], true);
        assert_eq!(v["Mods"]["Infinite:Kinetic"]["Enabled"], true);
        assert_eq!(v["Mods"]["Infinite:Kinetic"]["RequiredVersion"], "^0.1.0", "other fields stay");
        assert_eq!(v["Mods"]["Other:Thing"]["Enabled"], true, "the player's own choices stay");
        let keys: Vec<&String> = v.as_object().unwrap().keys().collect();
        assert_eq!(keys, ["Version", "ServerName", "Mods", "MaxPlayers"], "the order is kept");

        // Already right: nothing is written.
        let written = fs::metadata(&config).unwrap().modified().unwrap();
        assert!(!apply_to_world(&config, &s).unwrap());
        assert_eq!(fs::metadata(&config).unwrap().modified().unwrap(), written);
    }

    #[test]
    fn handles_worlds_without_mod_settings() {
        let dir = tempfile::tempdir().unwrap();
        let config = world(dir.path(), "Fresh", Value::Null);
        assert!(apply_to_world(&config, &switches(&["Infinite:API"], &[])).unwrap());
        assert_eq!(read(&config)["Mods"]["Infinite:API"]["Enabled"], true);

        let bare = dir.path().join("Bare");
        fs::create_dir_all(&bare).unwrap();
        fs::write(bare.join(WORLD_CONFIG), "\u{feff}{\"Version\": 4}").unwrap();
        assert!(apply_to_world(&bare.join(WORLD_CONFIG), &switches(&["Infinite:API"], &[])).unwrap());
        assert_eq!(read(&bare.join(WORLD_CONFIG))["Mods"]["Infinite:API"]["Enabled"], true);
    }

    #[test]
    fn switches_off_only_what_was_on() {
        let dir = tempfile::tempdir().unwrap();
        let config = world(dir.path(), "W", serde_json::json!({ "Infinite:Circuitry": { "Enabled": true } }));
        let s = switches(&[], &["Infinite:Circuitry", "Never:There"]);
        assert!(apply_to_world(&config, &s).unwrap());
        let v = read(&config);
        assert_eq!(v["Mods"]["Infinite:Circuitry"]["Enabled"], false);
        assert!(v["Mods"].get("Never:There").is_none(), "off is the default, so it isn't written");
        assert!(!apply_to_world(&config, &s).unwrap());
    }

    #[test]
    fn unreadable_settings_are_left_untouched() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("Broken");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join(WORLD_CONFIG), b"{ half written").unwrap();
        assert!(apply_to_world(&folder.join(WORLD_CONFIG), &switches(&["A:B"], &[])).is_err());
        assert_eq!(fs::read(folder.join(WORLD_CONFIG)).unwrap(), b"{ half written");
    }

    #[test]
    fn every_world_in_the_saves_folder() {
        let dir = tempfile::tempdir().unwrap();
        let a = world(dir.path(), "A", serde_json::json!({}));
        let b = world(dir.path(), "B", serde_json::json!({ "Infinite:API": { "Enabled": true } }));
        fs::create_dir_all(dir.path().join("Not a world")).unwrap();
        let updates = apply_to_saves(dir.path(), &switches(&["Infinite:API"], &[]));
        let outcome: Vec<(String, bool)> = updates.into_iter().map(|u| (u.world, u.result.unwrap())).collect();
        assert_eq!(outcome, [("A".to_string(), true), ("B".to_string(), false)]);
        assert_eq!(read(&a)["Mods"]["Infinite:API"]["Enabled"], true);
        assert_eq!(read(&b)["Mods"]["Infinite:API"]["Enabled"], true);
    }

    #[test]
    fn the_keeper_catches_new_worlds_and_settings_saved_over_ours() {
        let dir = tempfile::tempdir().unwrap();
        let mut keeper = Keeper::new(dir.path().to_path_buf(), switches(&["Infinite:API"], &[]));
        assert!(keeper.check().is_empty());

        // The player makes a world.
        let config = world(dir.path(), "New", serde_json::json!({}));
        let updates = keeper.check();
        assert_eq!(updates.len(), 1);
        assert_eq!(updates[0].world, "New");
        assert_eq!(read(&config)["Mods"]["Infinite:API"]["Enabled"], true);
        assert!(keeper.check().is_empty(), "nothing changed since");

        // The game saves its own settings over ours.
        std::thread::sleep(std::time::Duration::from_millis(20));
        world(dir.path(), "New", serde_json::json!({ "Infinite:API": { "Enabled": false } }));
        assert_eq!(keeper.check().len(), 1);
        assert_eq!(read(&config)["Mods"]["Infinite:API"]["Enabled"], true);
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
    }
}
