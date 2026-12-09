//! Giving a modpack its own mods and worlds inside the game's one UserData folder.
//!
//! The official Hytale Launcher always hands the game the same UserData folder: it keeps
//! `user_data` in `patchline.json` to itself and rewrites it whenever it starts. So an instance
//! can't have a UserData folder of its own. Instead, while an instance plays, its pack folders
//! (`Mods`, `Saves` and `Configs`) stand in for the player's own:
//!
//! - the player's own are moved aside into `UserData/Parked by Hytale Infinite` (renamed, never
//!   copied or deleted),
//! - links of the same names point at the instance's folders (directory junctions on Windows,
//!   which need no special rights; symlinks elsewhere),
//! - afterwards the links are removed and the player's folders moved back.
//!
//! Settings, keybinds and caches stay the player's own, so every pack plays like their normal game.
//! Only links that point into Hytale: Infinite's instances folder are ever removed, and undoing is
//! safe to repeat, so a crash part-way is repaired the next time.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::error::{Error, IoContext, Result};
use crate::fsutil::is_within;

/// The UserData folders an instance brings along: its mods, the worlds played with them, and
/// their configs. Everything else (settings, keybinds, server list, prefabs, caches) stays the
/// player's own.
pub const PACK_FOLDERS: [&str; 3] = ["Mods", "Saves", "Configs"];
/// Where the player's own folders wait meanwhile, inside their UserData.
pub const PARKING_DIR: &str = "Parked by Hytale Infinite";

/// What [`unlink`] found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unlinked {
    /// No pack folders were linked in.
    Nothing,
    /// The links are gone and the player's own folders are back.
    Restored,
    /// These parked folders can't go back: something else has taken their place.
    Stuck(Vec<PathBuf>),
}

/// Link the pack folders of `instance` (an instance's UserData) into `user_data`, parking the
/// player's own. Leftovers of an earlier session are undone first; if anything fails, everything
/// done so far is undone.
pub fn link(user_data: &Path, instance: &Path, instances_root: &Path) -> Result<()> {
    if let Unlinked::Stuck(stuck) = unlink(user_data, instances_root)? {
        return Err(stuck_error(user_data, &stuck));
    }
    let linked = link_all(user_data, instance);
    if linked.is_err() {
        let _ = unlink(user_data, instances_root);
    }
    linked
}

fn link_all(user_data: &Path, instance: &Path) -> Result<()> {
    let parking = user_data.join(PARKING_DIR);
    fs::create_dir_all(user_data).at(user_data)?;
    for name in PACK_FOLDERS {
        let source = instance.join(name);
        fs::create_dir_all(&source).at(&source)?;
        let live = user_data.join(name);
        if exists(&live) {
            let parked = parking.join(name);
            if exists(&parked) {
                return Err(Error::other(format!("{} is in the way", parked.display())));
            }
            fs::create_dir_all(&parking).at(&parking)?;
            fs::rename(&live, &parked).at(&live)?;
        }
        make_link(&source, &live).at(&live)?;
    }
    Ok(())
}

/// Undo [`link`] in `user_data`: remove links that point into `instances_root` and move the
/// player's parked folders back. Nothing else is touched.
pub fn unlink(user_data: &Path, instances_root: &Path) -> Result<Unlinked> {
    let parking = user_data.join(PARKING_DIR);
    let mut restored = false;
    let mut stuck = Vec::new();
    for name in PACK_FOLDERS {
        let live = user_data.join(name);
        if is_link_into(&live, instances_root) {
            remove_link(&live).at(&live)?;
            restored = true;
        }
        let parked = parking.join(name);
        if exists(&parked) {
            if exists(&live) {
                stuck.push(parked);
            } else {
                fs::rename(&parked, &live).at(&parked)?;
                restored = true;
            }
        }
    }
    // Only removed once it's empty.
    let _ = fs::remove_dir(&parking);
    Ok(if !stuck.is_empty() {
        Unlinked::Stuck(stuck)
    } else if restored {
        Unlinked::Restored
    } else {
        Unlinked::Nothing
    })
}

/// The error for parked folders that can't go back, telling the player where they are.
pub fn stuck_error(user_data: &Path, stuck: &[PathBuf]) -> Error {
    let names: Vec<String> =
        stuck.iter().filter_map(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).collect();
    let parking = user_data.join(PARKING_DIR);
    Error::other(format!(
        "Your own {} folder{} could not be put back, because \"{}\" has a new folder of the same name. \
         Yours are safe in \"{}\": move the ones you want to keep back into \"{}\", then try again.",
        names.join(" and "),
        if names.len() == 1 { "" } else { "s" },
        user_data.display(),
        parking.display(),
        user_data.display(),
    ))
}

/// Whether anything (a folder, a file or a link, even a broken one) is at `path`.
fn exists(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok()
}

/// Whether `path` is a link (a junction or a symlink) to somewhere inside `root`.
fn is_link_into(path: &Path, root: &Path) -> bool {
    let is_link = fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink());
    is_link && link_target(path).is_some_and(|target| is_within(&absolute(&target), &absolute(root)))
}

fn absolute(path: &Path) -> PathBuf {
    std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf())
}

#[cfg(windows)]
fn make_link(target: &Path, link: &Path) -> io::Result<()> {
    junction::create(target, link)
}

#[cfg(windows)]
fn link_target(link: &Path) -> Option<PathBuf> {
    junction::get_target(link).ok()
}

/// Removes the link itself; the folder it points at is untouched.
#[cfg(windows)]
fn remove_link(link: &Path) -> io::Result<()> {
    fs::remove_dir(link)
}

#[cfg(unix)]
fn make_link(target: &Path, link: &Path) -> io::Result<()> {
    std::os::unix::fs::symlink(target, link)
}

#[cfg(unix)]
fn link_target(link: &Path) -> Option<PathBuf> {
    fs::read_link(link).ok()
}

/// Removes the link itself; the folder it points at is untouched.
#[cfg(unix)]
fn remove_link(link: &Path) -> io::Result<()> {
    fs::remove_file(link)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixture {
        _tmp: tempfile::TempDir,
        user_data: PathBuf,
        instances: PathBuf,
        instance: PathBuf,
    }

    fn fixture() -> Fixture {
        let tmp = tempfile::tempdir().unwrap();
        let user_data = tmp.path().join("Hytale/UserData");
        let instances = tmp.path().join("Infinite/instances");
        let instance = instances.join("pack/UserData");
        fs::create_dir_all(user_data.join("Mods")).unwrap();
        fs::write(user_data.join("Mods/mine.jar"), b"mine").unwrap();
        fs::create_dir_all(user_data.join("Saves/My World")).unwrap();
        fs::write(user_data.join("Saves/My World/world.json"), b"{}").unwrap();
        fs::write(user_data.join("Settings.json"), b"{}").unwrap();
        fs::create_dir_all(instance.join("Mods")).unwrap();
        fs::write(instance.join("Mods/pack.jar"), b"pack").unwrap();
        Fixture { _tmp: tmp, user_data, instances, instance }
    }

    #[test]
    fn link_and_unlink_round_trip() {
        let f = fixture();
        link(&f.user_data, &f.instance, &f.instances).unwrap();

        // The game sees the pack's folders; the player's own are parked, everything else stays.
        assert_eq!(fs::read(f.user_data.join("Mods/pack.jar")).unwrap(), b"pack");
        assert!(!f.user_data.join("Mods/mine.jar").exists());
        assert!(is_link_into(&f.user_data.join("Saves"), &f.instances));
        assert!(f.instance.join("Saves").is_dir(), "the instance gets a Saves folder to link to");
        let parking = f.user_data.join(PARKING_DIR);
        assert!(parking.join("Mods/mine.jar").is_file());
        assert!(parking.join("Saves/My World/world.json").is_file());
        assert!(f.user_data.join("Settings.json").is_file());

        // What the game writes lands in the instance.
        fs::create_dir_all(f.user_data.join("Saves/Pack World")).unwrap();
        assert!(f.instance.join("Saves/Pack World").is_dir());

        assert_eq!(unlink(&f.user_data, &f.instances).unwrap(), Unlinked::Restored);
        assert_eq!(fs::read(f.user_data.join("Mods/mine.jar")).unwrap(), b"mine");
        assert!(f.user_data.join("Saves/My World/world.json").is_file());
        assert!(!f.user_data.join("Saves/Pack World").exists());
        assert!(!parking.exists());
        // The instance keeps its own.
        assert!(f.instance.join("Mods/pack.jar").is_file());
        assert!(f.instance.join("Saves/Pack World").is_dir());

        assert_eq!(unlink(&f.user_data, &f.instances).unwrap(), Unlinked::Nothing);
    }

    #[test]
    fn works_without_folders_of_the_players_own() {
        let f = fixture();
        fs::remove_dir_all(&f.user_data).unwrap();
        link(&f.user_data, &f.instance, &f.instances).unwrap();
        assert!(f.user_data.join("Mods/pack.jar").is_file());
        assert!(!f.user_data.join(PARKING_DIR).exists());
        assert_eq!(unlink(&f.user_data, &f.instances).unwrap(), Unlinked::Restored);
        assert!(!exists(&f.user_data.join("Mods")));
        assert!(!exists(&f.user_data.join("Saves")));
    }

    #[test]
    fn linking_again_first_undoes_leftovers() {
        let f = fixture();
        link(&f.user_data, &f.instance, &f.instances).unwrap();
        let other = f.instances.join("other/UserData");
        fs::create_dir_all(other.join("Mods")).unwrap();
        fs::write(other.join("Mods/other.jar"), b"other").unwrap();
        link(&f.user_data, &other, &f.instances).unwrap();
        assert!(f.user_data.join("Mods/other.jar").is_file());
        assert_eq!(unlink(&f.user_data, &f.instances).unwrap(), Unlinked::Restored);
        assert!(f.user_data.join("Mods/mine.jar").is_file());
    }

    #[test]
    fn the_players_own_links_are_left_alone() {
        let f = fixture();
        // The player keeps their worlds elsewhere, through a link of their own.
        let elsewhere = f.user_data.parent().unwrap().join("Elsewhere");
        fs::rename(f.user_data.join("Saves"), &elsewhere).unwrap();
        make_link(&elsewhere, &f.user_data.join("Saves")).unwrap();

        assert_eq!(unlink(&f.user_data, &f.instances).unwrap(), Unlinked::Nothing);
        link(&f.user_data, &f.instance, &f.instances).unwrap();
        assert!(is_link_into(&f.user_data.join("Saves"), &f.instances));
        assert_eq!(unlink(&f.user_data, &f.instances).unwrap(), Unlinked::Restored);
        assert!(is_link_into(&f.user_data.join("Saves"), &elsewhere));
        assert!(f.user_data.join("Saves/My World/world.json").is_file());
    }

    #[test]
    fn a_folder_in_the_way_keeps_the_players_parked() {
        let f = fixture();
        link(&f.user_data, &f.instance, &f.instances).unwrap();
        // Something replaced the link with a real folder meanwhile.
        remove_link(&f.user_data.join("Saves")).unwrap();
        fs::create_dir(f.user_data.join("Saves")).unwrap();

        let parked = f.user_data.join(PARKING_DIR).join("Saves");
        assert_eq!(unlink(&f.user_data, &f.instances).unwrap(), Unlinked::Stuck(vec![parked.clone()]));
        assert!(parked.join("My World/world.json").is_file(), "nothing is lost");
        assert!(f.user_data.join("Mods/mine.jar").is_file(), "the rest still comes back");
        let err = link(&f.user_data, &f.instance, &f.instances).unwrap_err();
        assert!(err.to_string().contains("Saves folder could not be put back"), "{err}");
    }

    #[test]
    fn a_failed_link_is_undone() {
        let f = fixture();
        // The instance can't get a Saves folder: a file has that name.
        fs::write(f.instance.join("Saves"), b"").unwrap();
        assert!(link(&f.user_data, &f.instance, &f.instances).is_err());
        assert!(f.user_data.join("Mods/mine.jar").is_file());
        assert!(f.user_data.join("Saves/My World").is_dir());
        assert!(!f.user_data.join(PARKING_DIR).exists());
    }
}
