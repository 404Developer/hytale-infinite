//! Instances: isolated Hytale `UserData` folders, each with its own mods, worlds and configs.
//!
//! ```text
//! instances/<id>/
//!   instance.json      this module's [`Instance`]
//!   UserData/          handed to the official launcher as its user data folder
//!     Mods/            enabled mods (what Hytale loads)
//!     Saves/ ...
//!   disabled-mods/     disabled mods, moved out of Mods/ so Hytale can't see them
//!   pack/              copy of the installed pack's pack.json + branding images
//! ```

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{Error, IoContext, Result};
use crate::fsutil::{
    copy_dir_all, hash_file, move_path, now_unix, read_json, remove_path, sanitize_file_name, slugify,
    write_json_pretty,
};
use crate::mod_fit::MisfitChoice;
use crate::modfile;
use crate::pack::{ModSource, PackBranding, PackLinks, PackManifest, is_url, is_valid_id, safe_branding_path};

pub const INSTANCE_FILE: &str = "instance.json";
pub const INSTANCE_FORMAT_VERSION: u32 = 1;
pub const USER_DATA_DIR: &str = "UserData";
pub const MODS_DIR: &str = "Mods";
pub const DISABLED_MODS_DIR: &str = "disabled-mods";
pub const PACK_DIR: &str = "pack";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Instance {
    pub format_version: u32,
    pub id: String,
    pub name: String,
    pub created_at: u64,
    #[serde(default)]
    pub last_played: Option<u64>,
    #[serde(default)]
    pub pack: Option<InstalledPack>,
    #[serde(default)]
    pub mods: Vec<InstalledMod>,
    /// Files written from the pack's overrides: path under UserData -> sha1 of what we wrote.
    /// Lets pack updates refresh configs the player never touched while keeping their edits.
    #[serde(default)]
    pub override_files: BTreeMap<String, String>,
    /// What the player chose to do about mods that aren't made for the installed Hytale.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub misfit_choice: Option<MisfitChoice>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct InstalledPack {
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub origin: Option<PackOrigin>,
    #[serde(default)]
    pub installed_at: u64,
}

/// Where a pack was installed from; used to look for updates.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum PackOrigin {
    /// Downloaded `.infpack` (or bare `pack.json`).
    Url { url: String },
    /// A `.infpack` file on disk.
    Archive { path: PathBuf },
    /// A pack folder on disk; re-synced on update (handy while developing a pack).
    Folder { path: PathBuf },
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ModOrigin {
    /// Installed and managed by the pack.
    Pack,
    /// Added by the player.
    User,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct InstalledMod {
    /// `pack:<mod id>`, `cf:<project id>` or `local:<file name>`.
    pub key: String,
    pub file_name: String,
    pub enabled: bool,
    pub origin: ModOrigin,
    #[serde(default)]
    pub required: bool,
    pub source: ModSource,
    pub name: String,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub authors: Vec<String>,
    /// `Group:Name` from the mod's manifest.json.
    #[serde(default)]
    pub hytale_id: Option<String>,
    #[serde(default)]
    pub icon_url: Option<String>,
    #[serde(default)]
    pub website: Option<String>,
    #[serde(default)]
    pub sha1: Option<String>,
    #[serde(default)]
    pub size: Option<u64>,
}

impl Instance {
    /// Whether this instance is the official Hytale: Infinite pack (see [`crate::pack::OFFICIAL_PACK_ID`]).
    pub fn is_official_pack(&self) -> bool {
        self.pack.as_ref().is_some_and(|p| p.id == crate::pack::OFFICIAL_PACK_ID)
    }
}

pub fn pack_mod_key(id: &str) -> String {
    format!("pack:{id}")
}
pub fn curseforge_mod_key(project_id: u64) -> String {
    format!("cf:{project_id}")
}
pub fn local_mod_key(file_name: &str) -> String {
    format!("local:{}", file_name.to_lowercase())
}

/// A mod plus whether its file is actually on disk.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModView {
    #[serde(flatten)]
    pub info: InstalledMod,
    pub present: bool,
}

/// Branding with local image paths resolved to absolute paths (URLs are passed through).
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedBranding {
    pub logo: Option<String>,
    pub background: Option<String>,
    pub icon: Option<String>,
    pub accent: Option<String>,
    pub accent_alt: Option<String>,
}

/// Compact view for lists and the launch target dropdown.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstanceSummary {
    pub id: String,
    pub name: String,
    pub pack: Option<InstalledPack>,
    pub mod_count: usize,
    pub enabled_mod_count: usize,
    pub missing_mod_count: usize,
    pub created_at: u64,
    pub last_played: Option<u64>,
    pub branding: ResolvedBranding,
    pub summary: Option<String>,
    pub links: PackLinks,
    pub news: Option<String>,
}

#[derive(Debug, Clone)]
pub struct InstanceStore {
    root: PathBuf,
}

impl InstanceStore {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }
    pub fn dir(&self, id: &str) -> PathBuf {
        self.root.join(id)
    }
    pub fn user_data_dir(&self, id: &str) -> PathBuf {
        self.dir(id).join(USER_DATA_DIR)
    }
    pub fn mods_dir(&self, id: &str) -> PathBuf {
        self.user_data_dir(id).join(MODS_DIR)
    }
    pub fn disabled_dir(&self, id: &str) -> PathBuf {
        self.dir(id).join(DISABLED_MODS_DIR)
    }
    pub fn pack_dir(&self, id: &str) -> PathBuf {
        self.dir(id).join(PACK_DIR)
    }

    fn check_id(id: &str) -> Result<()> {
        if is_valid_id(id) { Ok(()) } else { Err(Error::InstanceNotFound(id.to_string())) }
    }

    pub fn exists(&self, id: &str) -> bool {
        is_valid_id(id) && self.dir(id).join(INSTANCE_FILE).is_file()
    }

    pub fn list(&self) -> Result<Vec<Instance>> {
        let mut out = Vec::new();
        let Ok(rd) = fs::read_dir(&self.root) else { return Ok(out) };
        for entry in rd.flatten() {
            let Some(id) = entry.file_name().to_str().map(str::to_string) else { continue };
            if !self.exists(&id) {
                continue;
            }
            match self.load(&id) {
                Ok(inst) => out.push(inst),
                Err(err) => tracing::warn!("skipping broken instance {id}: {err}"),
            }
        }
        out.sort_by(|a, b| {
            b.last_played
                .unwrap_or(0)
                .cmp(&a.last_played.unwrap_or(0))
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        Ok(out)
    }

    pub fn load(&self, id: &str) -> Result<Instance> {
        Self::check_id(id)?;
        let file = self.dir(id).join(INSTANCE_FILE);
        if !file.is_file() {
            return Err(Error::InstanceNotFound(id.to_string()));
        }
        let mut inst: Instance = read_json(&file)?;
        inst.id = id.to_string(); // the folder name is authoritative
        Ok(inst)
    }

    pub fn save(&self, inst: &Instance) -> Result<()> {
        Self::check_id(&inst.id)?;
        write_json_pretty(&self.dir(&inst.id).join(INSTANCE_FILE), inst)
    }

    /// A free instance id derived from `name`.
    pub fn unique_id(&self, name: &str) -> String {
        let mut base = slugify(name);
        if base.len() < 2 {
            base = format!("{base}-instance");
        }
        if !self.dir(&base).exists() {
            return base;
        }
        (2..)
            .map(|n| format!("{base}-{n}"))
            .find(|candidate| !self.dir(candidate).exists())
            .expect("an unused id exists")
    }

    pub fn create(&self, name: &str) -> Result<Instance> {
        let name = name.trim();
        let name = if name.is_empty() { "New Instance" } else { name };
        let id = self.unique_id(name);
        for dir in [self.mods_dir(&id), self.disabled_dir(&id)] {
            fs::create_dir_all(&dir).at(&dir)?;
        }
        let inst = Instance {
            format_version: INSTANCE_FORMAT_VERSION,
            id,
            name: name.to_string(),
            created_at: now_unix(),
            last_played: None,
            pack: None,
            mods: Vec::new(),
            override_files: BTreeMap::new(),
            misfit_choice: None,
        };
        self.save(&inst)?;
        Ok(inst)
    }

    pub fn delete(&self, id: &str) -> Result<()> {
        Self::check_id(id)?;
        remove_path(&self.dir(id))
    }

    /// Where a mod's file lives right now (depends on its enabled state).
    pub fn mod_file_path(&self, instance_id: &str, m: &InstalledMod) -> PathBuf {
        let dir = if m.enabled { self.mods_dir(instance_id) } else { self.disabled_dir(instance_id) };
        dir.join(&m.file_name)
    }

    /// Remove a mod file from both the enabled and disabled folders.
    pub fn remove_mod_files(&self, instance_id: &str, file_name: &str) -> Result<()> {
        remove_path(&self.mods_dir(instance_id).join(file_name))?;
        remove_path(&self.disabled_dir(instance_id).join(file_name))
    }

    /// Copy `src` (file or folder) into the instance under `file_name`.
    pub fn place_mod_file(&self, instance_id: &str, src: &Path, file_name: &str, enabled: bool) -> Result<PathBuf> {
        self.remove_mod_files(instance_id, file_name)?;
        let dir = if enabled { self.mods_dir(instance_id) } else { self.disabled_dir(instance_id) };
        fs::create_dir_all(&dir).at(&dir)?;
        let dst = dir.join(file_name);
        if src.is_dir() {
            copy_dir_all(src, &dst)?;
        } else {
            fs::copy(src, &dst).at(&dst)?;
        }
        Ok(dst)
    }

    /// A file name for `key` that no *other* mod in the instance uses.
    pub fn unique_file_name(inst: &Instance, desired: &str, key: &str) -> String {
        let desired = sanitize_file_name(desired);
        let taken = |name: &str| inst.mods.iter().any(|m| m.key != key && m.file_name.eq_ignore_ascii_case(name));
        if !taken(&desired) {
            return desired;
        }
        let (stem, ext) = match desired.rsplit_once('.') {
            Some((s, e)) if !s.is_empty() => (s.to_string(), format!(".{e}")),
            _ => (desired.clone(), String::new()),
        };
        (2..).map(|n| format!("{stem}-{n}{ext}")).find(|c| !taken(c)).expect("a free name exists")
    }

    /// Move a mod's file into the enabled (`Mods/`) or disabled folder. Doesn't save.
    pub fn relocate_mod(&self, inst: &mut Instance, idx: usize, enabled: bool) -> Result<()> {
        let m = inst.mods[idx].clone();
        if m.enabled == enabled {
            return Ok(());
        }
        let from = self.mod_file_path(&inst.id, &m);
        let to_dir = if enabled { self.mods_dir(&inst.id) } else { self.disabled_dir(&inst.id) };
        let to = to_dir.join(&m.file_name);
        if from.exists() {
            remove_path(&to)?;
            move_path(&from, &to)?;
        }
        inst.mods[idx].enabled = enabled;
        Ok(())
    }

    pub fn set_mod_enabled(&self, inst: &mut Instance, key: &str, enabled: bool) -> Result<()> {
        let idx = inst.mods.iter().position(|m| m.key == key).ok_or_else(|| Error::ModNotFound(key.to_string()))?;
        if inst.mods[idx].required && !enabled {
            return Err(Error::ModRequired(inst.mods[idx].name.clone()));
        }
        if inst.mods[idx].enabled == enabled {
            return Ok(());
        }
        self.relocate_mod(inst, idx, enabled)?;
        self.save(inst)
    }

    pub fn remove_mod(&self, inst: &mut Instance, key: &str) -> Result<()> {
        let idx = inst.mods.iter().position(|m| m.key == key).ok_or_else(|| Error::ModNotFound(key.to_string()))?;
        if inst.mods[idx].origin == ModOrigin::Pack && inst.mods[idx].required {
            return Err(Error::ModRequired(inst.mods[idx].name.clone()));
        }
        let m = inst.mods.remove(idx);
        self.remove_mod_files(&inst.id, &m.file_name)?;
        self.save(inst)
    }

    /// Add a mod file or folder from the player's disk.
    pub fn add_local_mod(&self, inst: &mut Instance, src: &Path) -> Result<InstalledMod> {
        if !modfile::is_mod_candidate(src) {
            return Err(Error::other(format!(
                "{} is not a Hytale mod (expected a .jar, a .zip, or a folder with manifest.json)",
                src.display()
            )));
        }
        let original = src
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .ok_or_else(|| Error::other("invalid file name"))?;
        let key = local_mod_key(&original);
        if let Some(old) = inst.mods.iter().find(|m| m.key == key).cloned() {
            self.remove_mod_files(&inst.id, &old.file_name)?;
            inst.mods.retain(|m| m.key != key);
        }
        let file_name = Self::unique_file_name(inst, &original, &key);
        let dst = self.place_mod_file(&inst.id, src, &file_name, true)?;
        let m = local_entry(&dst, &key, &file_name, true);
        inst.mods.push(m.clone());
        self.save(inst)?;
        Ok(m)
    }

    /// Bring `instance.json` in line with what's on disk: pick up mods the player dropped into the
    /// folders by hand, notice files moved between enabled/disabled, forget deleted local mods.
    /// Returns `true` if anything changed (the caller should save).
    pub fn reconcile(&self, inst: &mut Instance) -> Result<bool> {
        let mods_dir = self.mods_dir(&inst.id);
        let disabled_dir = self.disabled_dir(&inst.id);
        let mut changed = false;

        let mut kept = Vec::with_capacity(inst.mods.len());
        for mut m in std::mem::take(&mut inst.mods) {
            let in_mods = mods_dir.join(&m.file_name).exists();
            let in_disabled = disabled_dir.join(&m.file_name).exists();
            match (in_mods, in_disabled) {
                (true, _) if !m.enabled => {
                    m.enabled = true;
                    changed = true;
                }
                (false, true) if m.enabled => {
                    m.enabled = false;
                    changed = true;
                }
                (false, false) if m.source == ModSource::Local => {
                    changed = true;
                    continue; // deleted by the player
                }
                _ => {}
            }
            kept.push(m);
        }
        inst.mods = kept;

        for (dir, enabled) in [(&mods_dir, true), (&disabled_dir, false)] {
            let Ok(rd) = fs::read_dir(dir) else { continue };
            for entry in rd.flatten() {
                let path = entry.path();
                let Some(name) = entry.file_name().to_str().map(str::to_string) else { continue };
                // The All mods row is the launcher's own, made to match the mods: not one of them.
                if name.starts_with('.') || !modfile::is_mod_candidate(&path) || crate::all_mods::is_row(&path) {
                    continue;
                }
                if inst.mods.iter().any(|m| m.file_name.eq_ignore_ascii_case(&name)) {
                    continue;
                }
                let key = local_mod_key(&name);
                if inst.mods.iter().any(|m| m.key == key) {
                    continue;
                }
                inst.mods.push(local_entry(&path, &key, &name, enabled));
                changed = true;
            }
        }
        Ok(changed)
    }

    pub fn mod_views(&self, inst: &Instance) -> Vec<ModView> {
        inst.mods
            .iter()
            .map(|m| ModView { present: self.mod_file_path(&inst.id, m).exists(), info: m.clone() })
            .collect()
    }

    /// The pack manifest stored with the instance, if a pack is installed.
    pub fn pack_manifest(&self, id: &str) -> Option<PackManifest> {
        read_json(&self.pack_dir(id).join(crate::pack::PACK_MANIFEST_FILE)).ok()
    }

    pub fn resolved_branding(&self, id: &str, branding: &PackBranding) -> ResolvedBranding {
        let pack_dir = self.pack_dir(id);
        let resolve = |v: &Option<String>| -> Option<String> {
            let v = v.as_ref()?;
            if is_url(v) {
                return Some(v.clone());
            }
            let p = safe_branding_path(&pack_dir, v)?;
            p.is_file().then(|| p.to_string_lossy().into_owned())
        };
        ResolvedBranding {
            logo: resolve(&branding.logo),
            background: resolve(&branding.background),
            icon: resolve(&branding.icon),
            accent: branding.accent.clone(),
            accent_alt: branding.accent_alt.clone(),
        }
    }

    pub fn summary(&self, inst: &Instance) -> InstanceSummary {
        let manifest = inst.pack.as_ref().and_then(|_| self.pack_manifest(&inst.id));
        let views = self.mod_views(inst);
        InstanceSummary {
            id: inst.id.clone(),
            name: inst.name.clone(),
            pack: inst.pack.clone(),
            mod_count: views.len(),
            enabled_mod_count: views.iter().filter(|v| v.info.enabled).count(),
            missing_mod_count: views.iter().filter(|v| !v.present).count(),
            created_at: inst.created_at,
            last_played: inst.last_played,
            branding: manifest.as_ref().map(|m| self.resolved_branding(&inst.id, &m.branding)).unwrap_or_default(),
            summary: manifest.as_ref().map(|m| m.summary.clone()).filter(|s| !s.is_empty()),
            links: manifest.as_ref().map(|m| m.links.clone()).unwrap_or_default(),
            news: manifest.and_then(|m| m.news),
        }
    }
}

/// An entry for a mod found on disk / added by the player.
fn local_entry(path: &Path, key: &str, file_name: &str, enabled: bool) -> InstalledMod {
    let meta = modfile::read_metadata(path).unwrap_or_default();
    let hashes = if path.is_file() { hash_file(path).ok() } else { None };
    let stem = Path::new(file_name)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| file_name.to_string());
    InstalledMod {
        key: key.to_string(),
        file_name: file_name.to_string(),
        enabled,
        origin: ModOrigin::User,
        required: false,
        source: ModSource::Local,
        name: meta.name.clone().unwrap_or(stem),
        version: meta.version.clone(),
        category: None,
        description: meta.description.clone(),
        authors: meta.authors.clone(),
        hytale_id: meta.hytale_id(),
        icon_url: None,
        website: meta.website.clone(),
        sha1: hashes.as_ref().map(|h| h.sha1.clone()),
        size: hashes.map(|h| h.size),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn jar(path: &Path, group: &str, name: &str) {
        let f = fs::File::create(path).unwrap();
        let mut z = zip::ZipWriter::new(f);
        z.start_file("manifest.json", zip::write::SimpleFileOptions::default()).unwrap();
        write!(z, r#"{{"Group":"{group}","Name":"{name}","Version":"1.0.0"}}"#).unwrap();
        z.finish().unwrap();
    }

    #[test]
    fn create_toggle_remove_and_reconcile() {
        let tmp = tempfile::tempdir().unwrap();
        let store = InstanceStore::new(tmp.path().join("instances"));
        let mut inst = store.create("Hytale: Infinite").unwrap();
        assert_eq!(inst.id, "hytale-infinite");
        assert_eq!(store.create("Hytale: Infinite").unwrap().id, "hytale-infinite-2");

        let src = tmp.path().join("cool-mod.jar");
        jar(&src, "Cool", "Mod");
        let m = store.add_local_mod(&mut inst, &src).unwrap();
        assert_eq!(m.hytale_id.as_deref(), Some("Cool:Mod"));
        assert!(store.mods_dir(&inst.id).join("cool-mod.jar").is_file());

        store.set_mod_enabled(&mut inst, &m.key, false).unwrap();
        assert!(!store.mods_dir(&inst.id).join("cool-mod.jar").exists());
        assert!(store.disabled_dir(&inst.id).join("cool-mod.jar").is_file());

        // Player drops a jar in by hand; reconcile adopts it.
        jar(&store.mods_dir(&inst.id).join("dropped.jar"), "Drop", "Ped");
        assert!(store.reconcile(&mut inst).unwrap());
        assert!(inst.mods.iter().any(|m| m.file_name == "dropped.jar" && m.enabled));

        // Player deletes a local mod by hand; reconcile forgets it.
        fs::remove_file(store.disabled_dir(&inst.id).join("cool-mod.jar")).unwrap();
        assert!(store.reconcile(&mut inst).unwrap());
        assert!(!inst.mods.iter().any(|m| m.file_name == "cool-mod.jar"));

        let reloaded = {
            store.save(&inst).unwrap();
            store.load(&inst.id).unwrap()
        };
        assert_eq!(reloaded.mods.len(), 1);

        store.remove_mod(&mut inst, &reloaded.mods[0].key).unwrap();
        assert!(inst.mods.is_empty());
        assert!(!store.mods_dir(&inst.id).join("dropped.jar").exists());
    }

    #[test]
    fn required_mods_cannot_be_disabled() {
        let tmp = tempfile::tempdir().unwrap();
        let store = InstanceStore::new(tmp.path());
        let mut inst = store.create("Pack").unwrap();
        inst.mods.push(InstalledMod {
            key: pack_mod_key("core"),
            file_name: "core.jar".into(),
            enabled: true,
            origin: ModOrigin::Pack,
            required: true,
            source: ModSource::Curseforge { project_id: 1, file_id: 2 },
            name: "Core".into(),
            version: None,
            category: None,
            description: None,
            authors: vec![],
            hytale_id: None,
            icon_url: None,
            website: None,
            sha1: None,
            size: None,
        });
        assert!(matches!(store.set_mod_enabled(&mut inst, "pack:core", false), Err(Error::ModRequired(_))));
        assert!(matches!(store.remove_mod(&mut inst, "pack:core"), Err(Error::ModRequired(_))));
    }

    #[test]
    fn rejects_traversal_ids() {
        let tmp = tempfile::tempdir().unwrap();
        let store = InstanceStore::new(tmp.path());
        assert!(store.load("../etc").is_err());
        assert!(store.delete("..").is_err());
    }

    #[test]
    fn unique_file_names() {
        let tmp = tempfile::tempdir().unwrap();
        let store = InstanceStore::new(tmp.path());
        let mut inst = store.create("x").unwrap();
        inst.mods.push(InstalledMod {
            key: "a".into(),
            file_name: "mod.jar".into(),
            enabled: true,
            origin: ModOrigin::User,
            required: false,
            source: ModSource::Local,
            name: "A".into(),
            version: None,
            category: None,
            description: None,
            authors: vec![],
            hytale_id: None,
            icon_url: None,
            website: None,
            sha1: None,
            size: None,
        });
        assert_eq!(InstanceStore::unique_file_name(&inst, "mod.jar", "b"), "mod-2.jar");
        assert_eq!(InstanceStore::unique_file_name(&inst, "mod.jar", "a"), "mod.jar");
        assert_eq!(InstanceStore::unique_file_name(&inst, "../x.jar", "b"), "_x.jar");
    }
}
