//! The All mods row: a mod of the launcher's own in an instance's `Mods` folder, which does nothing
//! but depend on every other mod there.
//!
//! Hytale ticks a mod's dependencies when it is ticked in a world's Mods settings, so ticking this
//! one row ticks every mod in the pack, and the player can untick the ones they don't want: one
//! click instead of one for each of hundreds of mods. (Hytale's create screen starts every box
//! off, and its code decides that, so its own screens can't start with every box ticked.)
//!
//! Unticking the row leaves the other boxes as they are. Hytale unticks only the mods that depend
//! on the one unticked, and the row depends on every mod, so unticking any mod unticks the row too.
//! If every mod also depended on the row, unticking any one mod would untick them all.
//!
//! The row is a folder holding a `manifest.json` and nothing else, which Hytale loads as an empty
//! asset pack. It is written before every launch to match the instance's mods, and removed when
//! there are fewer than two. A world must never run it with one of its mods off: Hytale's server
//! then fails to start (measured with Hytale 0.7.7). Hytale's own screens switch it off along with
//! any mod it depends on, and the launcher makes sure of it in every world ([`crate::world_mods`]).
//! The launcher leaves it out of the instance's list of mods, and so out of exported packs.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use serde_json::{Map, Value, json};

use crate::error::{IoContext, Result};
use crate::fsutil::{atomic_write, remove_path};

/// The row's folder in an instance's `Mods` folder.
pub const FOLDER: &str = "All mods (Hytale Infinite)";
/// The row's name in Hytale's list of mods.
pub const NAME: &str = "All mods";
/// The row's Hytale id (`Group:Name`).
pub const ID: &str = "HytaleInfinite:All mods";
const GROUP: &str = "HytaleInfinite";
const MANIFEST: &str = "manifest.json";

/// Whether `path` is the row's folder.
pub fn is_row(path: &Path) -> bool {
    path.file_name().is_some_and(|name| name.to_string_lossy().eq_ignore_ascii_case(FOLDER))
}

/// Whether the instance whose `Mods` folder is `mods_dir` has the row.
pub fn is_installed(mods_dir: &Path) -> bool {
    mods_dir.join(FOLDER).join(MANIFEST).is_file()
}

/// The row's manifest, for an instance called `pack_name` that runs `mods` (Hytale ids), in a
/// game whose version is `game_version`.
pub fn manifest(pack_name: &str, mods: &BTreeSet<String>, game_version: Option<&str>) -> Value {
    // Hytale checks a mod's target against its own version, and warns about one that isn't
    // "^version" or "=version".
    let target = game_version.filter(|v| is_version(v)).map_or_else(|| "*".to_string(), |v| format!("^{v}"));
    let dependencies: Map<String, Value> = mods.iter().map(|id| (id.clone(), json!("*"))).collect();
    json!({
        "Group": GROUP,
        "Name": NAME,
        "Version": "1.0.0",
        "Description": format!(
            "Tick this to tick every mod in {pack_name}, then untick the ones you don't want. \
             Unticking it leaves the other boxes as they are."
        ),
        "Authors": [{ "Name": "Hytale: Infinite" }],
        "ServerVersion": target,
        "Dependencies": dependencies,
        "OptionalDependencies": {},
        "LoadBefore": {},
        "DisabledByDefault": false,
        "IncludesAssetPack": false,
        "SubPlugins": [],
    })
}

/// `major.minor.patch`, in digits.
fn is_version(v: &str) -> bool {
    let parts: Vec<&str> = v.split('.').collect();
    parts.len() == 3 && parts.iter().all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
}

/// Bring the row in an instance's `Mods` folder (`mods_dir`) in line with the mods it runs: there
/// for two mods or more, gone otherwise. The file is only written when it changes. Returns whether
/// the instance has the row now.
pub fn write(mods_dir: &Path, pack_name: &str, mods: &BTreeSet<String>, game_version: Option<&str>) -> Result<bool> {
    let dir = mods_dir.join(FOLDER);
    if mods.len() < 2 {
        remove_path(&dir)?;
        return Ok(false);
    }
    let bytes = serde_json::to_vec_pretty(&manifest(pack_name, mods, game_version))?;
    let path = dir.join(MANIFEST);
    if fs::read(&path).is_ok_and(|old| old == bytes) {
        return Ok(true);
    }
    fs::create_dir_all(&dir).at(&dir)?;
    atomic_write(&path, &bytes)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modfile;

    fn ids(list: &[&str]) -> BTreeSet<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn depends_on_every_mod_and_targets_the_game() {
        let m = manifest("Hytale: Infinite", &ids(&["Infinite:API", "Infinite:Kinetic"]), Some("0.7.7"));
        assert_eq!(m["Dependencies"], json!({ "Infinite:API": "*", "Infinite:Kinetic": "*" }));
        assert_eq!(m["ServerVersion"], "^0.7.7");
        assert_eq!(format!("{}:{}", m["Group"].as_str().unwrap(), m["Name"].as_str().unwrap()), ID);
        assert!(m["Description"].as_str().unwrap().contains("every mod in Hytale: Infinite"));
        assert!(m.get("Main").is_none(), "no code: an empty asset pack");

        assert_eq!(manifest("P", &ids(&["A:B", "C:D"]), None)["ServerVersion"], "*");
        assert_eq!(manifest("P", &ids(&["A:B", "C:D"]), Some("2026.1-beta"))["ServerVersion"], "*");
    }

    #[test]
    fn is_written_for_two_mods_or_more() {
        let mods = tempfile::tempdir().unwrap();
        let two = ids(&["Infinite:API", "Infinite:Kinetic"]);
        assert!(!is_installed(mods.path()));
        assert!(write(mods.path(), "Pack", &two, Some("0.7.7")).unwrap());
        assert!(is_installed(mods.path()));

        // Hytale reads it as a mod with the row's id, and the launcher can tell it from the others.
        let folder = mods.path().join(FOLDER);
        assert!(modfile::is_mod_candidate(&folder));
        assert_eq!(modfile::read_metadata(&folder).unwrap().hytale_id().as_deref(), Some(ID));
        assert!(is_row(&folder));
        assert!(!is_row(&mods.path().join("Infinite-API-0.1.0.jar")));

        // Unchanged: left as it is.
        let manifest_path = folder.join(MANIFEST);
        let written = fs::metadata(&manifest_path).unwrap().modified().unwrap();
        assert!(write(mods.path(), "Pack", &two, Some("0.7.7")).unwrap());
        assert_eq!(fs::metadata(&manifest_path).unwrap().modified().unwrap(), written);

        // A mod added: rewritten to depend on it too.
        let three = ids(&["Infinite:API", "Infinite:Kinetic", "Infinite:Circuitry"]);
        assert!(write(mods.path(), "Pack", &three, Some("0.7.7")).unwrap());
        assert_eq!(modfile::read_metadata(&folder).unwrap().dependencies.len(), 3);

        // Down to one mod: nothing to tick all of.
        assert!(!write(mods.path(), "Pack", &ids(&["Infinite:API"]), Some("0.7.7")).unwrap());
        assert!(!folder.exists());
        assert!(!write(mods.path(), "Pack", &BTreeSet::new(), None).unwrap());
    }
}
