//! The Infinite pack format (v1). Specification: `docs/PACK_FORMAT.md`.
//!
//! A pack is a folder (or a `.infpack` zip of that folder) containing:
//! ```text
//! pack.json        manifest (this module)
//! branding/        optional logo / background / icon referenced from the manifest
//! overrides/       files copied into the instance's UserData (configs, worlds, ...)
//! mods/            optional mod files shipped inside the pack (`"type": "file"` sources)
//! ```
//! Mods hosted on CurseForge are referenced by project/file id and downloaded from CurseForge,
//! so pack authors never redistribute other people's work.

use std::collections::HashSet;
use std::fs;
use std::io::{BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{Error, IoContext, Result};
use crate::fsutil::{list_files_relative, read_json, safe_join};

pub const PACK_FORMAT_VERSION: u32 = 1;
pub const PACK_MANIFEST_FILE: &str = "pack.json";
pub const PACK_FILE_EXTENSION: &str = "infpack";
pub const DEFAULT_OVERRIDES_DIR: &str = "overrides";
/// The official Hytale: Infinite pack. Only it wears the launcher's branding in the game (the
/// window title and the menu logo); the plain game and other packs look like themselves.
pub const OFFICIAL_PACK_ID: &str = "hytale-infinite";

/// Hard limits that protect against hostile archives.
const MAX_ARCHIVE_ENTRIES: usize = 50_000;
const MAX_ARCHIVE_BYTES: u64 = 4 * 1024 * 1024 * 1024;

fn yes() -> bool {
    true
}
fn is_true(b: &bool) -> bool {
    *b
}
fn default_overrides() -> String {
    DEFAULT_OVERRIDES_DIR.to_string()
}
fn is_default_overrides(s: &String) -> bool {
    s == DEFAULT_OVERRIDES_DIR
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PackManifest {
    #[serde(rename = "$schema", default, skip_serializing_if = "Option::is_none")]
    pub schema: Option<String>,
    pub format_version: u32,
    /// Unique, stable identifier: lowercase letters, digits, `-`, `_`, `.`.
    pub id: String,
    pub name: String,
    /// Pack version, semver recommended (`1.4.0`).
    pub version: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub summary: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub authors: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub license: Option<String>,
    #[serde(default, skip_serializing_if = "PackLinks::is_empty")]
    pub links: PackLinks,
    /// URL of a news feed shown in the launcher when this pack is selected.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub news: Option<String>,
    #[serde(default, skip_serializing_if = "PackBranding::is_empty")]
    pub branding: PackBranding,
    #[serde(default, skip_serializing_if = "PackGame::is_empty")]
    pub game: PackGame,
    #[serde(default)]
    pub mods: Vec<PackMod>,
    /// Folder inside the pack copied into the instance's UserData.
    #[serde(default = "default_overrides", skip_serializing_if = "is_default_overrides")]
    pub overrides: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PackLinks {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub website: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub discord: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub issues: Option<String>,
}

impl PackLinks {
    pub fn is_empty(&self) -> bool {
        self.website.is_none() && self.discord.is_none() && self.source.is_none() && self.issues.is_none()
    }
}

/// Images are paths inside the pack (`branding/logo.png`) or absolute `https://` URLs.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PackBranding {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub logo: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    /// Primary accent colour, `#rrggbb`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accent: Option<String>,
    /// Secondary accent colour for gradients, `#rrggbb`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accent_alt: Option<String>,
}

impl PackBranding {
    pub fn is_empty(&self) -> bool {
        self.logo.is_none()
            && self.background.is_none()
            && self.icon.is_none()
            && self.accent.is_none()
            && self.accent_alt.is_none()
    }

    /// Branding image paths that point inside the pack.
    pub fn local_files(&self) -> Vec<&str> {
        [&self.logo, &self.background, &self.icon]
            .into_iter()
            .flatten()
            .map(String::as_str)
            .filter(|p| !is_url(p))
            .collect()
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PackGame {
    /// Recommended Hytale patchline, e.g. `release`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub patchline: Option<String>,
    /// Oldest Hytale version the pack supports (informational).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_version: Option<String>,
}

impl PackGame {
    pub fn is_empty(&self) -> bool {
        self.patchline.is_none() && self.min_version.is_none()
    }
}

/// Where a mod file comes from.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum ModSource {
    /// A file on CurseForge, downloaded through the CurseForge API.
    #[serde(rename_all = "camelCase")]
    Curseforge { project_id: u64, file_id: u64 },
    /// A direct download. Must be `https://` and must declare a hash.
    #[serde(rename_all = "camelCase")]
    Url {
        url: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        file_name: Option<String>,
    },
    /// A file shipped inside the pack, e.g. `mods/infinite-core-1.0.0.jar`.
    File { path: String },
    /// Added by the player from their own disk. Only valid in instances, never in packs.
    Local,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Hashes {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha1: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
}

impl Hashes {
    pub fn is_empty(&self) -> bool {
        self.sha1.is_none() && self.sha256.is_none()
    }
    pub fn normalized(&self) -> Hashes {
        Hashes {
            sha1: self.sha1.as_ref().map(|h| h.trim().to_ascii_lowercase()),
            sha256: self.sha256.as_ref().map(|h| h.trim().to_ascii_lowercase()),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PackMod {
    /// Unique within the pack and stable across pack versions (used to carry the player's
    /// enabled/disabled choice through updates).
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Grouping shown in the launcher's mod list ("Core", "Quality of Life", ...).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Required mods can't be turned off by players. Defaults to `true`.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub required: bool,
    /// For optional mods: enabled on first install? Defaults to `true`.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub enabled_by_default: bool,
    pub source: ModSource,
    #[serde(default, skip_serializing_if = "Hashes::is_empty")]
    pub hashes: Hashes,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
}

pub fn is_url(s: &str) -> bool {
    s.starts_with("https://") || s.starts_with("http://")
}

/// Resolve a branding image path inside a pack folder; `None` if it would escape the folder.
pub fn safe_branding_path(pack_root: &Path, rel: &str) -> Option<PathBuf> {
    safe_join(pack_root, rel).ok()
}

/// Pack and mod ids: 2-64 chars of `[a-z0-9._-]`, starting with a letter or digit.
pub fn is_valid_id(s: &str) -> bool {
    let len_ok = (2..=64).contains(&s.len());
    let first_ok = s.chars().next().is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit());
    len_ok
        && first_ok
        && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '_' | '.'))
}

fn is_hex_color(s: &str) -> bool {
    s.len() == 7 && s.starts_with('#') && s[1..].chars().all(|c| c.is_ascii_hexdigit())
}

fn is_hex_of_len(s: &str, len: usize) -> bool {
    s.len() == len && s.chars().all(|c| c.is_ascii_hexdigit())
}

impl PackManifest {
    pub fn new(id: impl Into<String>, name: impl Into<String>, version: impl Into<String>) -> Self {
        Self {
            schema: None,
            format_version: PACK_FORMAT_VERSION,
            id: id.into(),
            name: name.into(),
            version: version.into(),
            summary: String::new(),
            description: None,
            authors: Vec::new(),
            license: None,
            links: PackLinks::default(),
            news: None,
            branding: PackBranding::default(),
            game: PackGame::default(),
            mods: Vec::new(),
            overrides: default_overrides(),
        }
    }

    pub fn mod_by_id(&self, id: &str) -> Option<&PackMod> {
        self.mods.iter().find(|m| m.id == id)
    }

    /// Check the manifest. Hard problems are errors; soft problems are returned as warnings.
    pub fn validate(&self) -> Result<Vec<String>> {
        let mut warnings = Vec::new();
        let bad = |msg: String| Err(Error::InvalidPack(msg));

        if self.format_version == 0 {
            return bad("formatVersion must be 1".into());
        }
        if self.format_version > PACK_FORMAT_VERSION {
            return bad(format!(
                "this pack uses format version {}, but this launcher only understands up to {}. Update the launcher.",
                self.format_version, PACK_FORMAT_VERSION
            ));
        }
        if !is_valid_id(&self.id) {
            return bad(format!(
                "id \"{}\" must be 2-64 characters of lowercase letters, digits, '-', '_' or '.'",
                self.id
            ));
        }
        if self.name.trim().is_empty() {
            return bad("name must not be empty".into());
        }
        if self.version.trim().is_empty() {
            return bad("version must not be empty".into());
        }
        if semver::Version::parse(&self.version).is_err() {
            warnings.push(format!("version \"{}\" is not semver; updates are compared as text", self.version));
        }
        let dummy = Path::new("pack-root");
        safe_join(dummy, &self.overrides).map_err(|_| {
            Error::InvalidPack(format!("overrides path \"{}\" is not a safe relative path", self.overrides))
        })?;
        for (label, value) in [
            ("branding.logo", &self.branding.logo),
            ("branding.background", &self.branding.background),
            ("branding.icon", &self.branding.icon),
        ] {
            if let Some(v) = value
                && !is_url(v)
                && safe_join(dummy, v).is_err()
            {
                return bad(format!("{label} \"{v}\" must be an https:// URL or a relative path inside the pack"));
            }
        }
        for (label, value) in
            [("branding.accent", &self.branding.accent), ("branding.accentAlt", &self.branding.accent_alt)]
        {
            if let Some(v) = value
                && !is_hex_color(v)
            {
                warnings.push(format!("{label} \"{v}\" is not a #rrggbb colour and will be ignored"));
            }
        }
        if let Some(news) = &self.news
            && !news.starts_with("https://")
        {
            warnings.push("news should be an https:// URL".into());
        }

        let mut ids = HashSet::new();
        let mut cf_files = HashSet::new();
        for m in &self.mods {
            if !is_valid_id(&m.id) {
                return bad(format!(
                    "mod id \"{}\" must be 2-64 characters of lowercase letters, digits, '-', '_' or '.'",
                    m.id
                ));
            }
            if !ids.insert(m.id.as_str()) {
                return bad(format!("mod id \"{}\" is used more than once", m.id));
            }
            let hashes = m.hashes.normalized();
            if let Some(h) = &hashes.sha1
                && !is_hex_of_len(h, 40)
            {
                return bad(format!("mod \"{}\": hashes.sha1 must be 40 hex characters", m.id));
            }
            if let Some(h) = &hashes.sha256
                && !is_hex_of_len(h, 64)
            {
                return bad(format!("mod \"{}\": hashes.sha256 must be 64 hex characters", m.id));
            }
            match &m.source {
                ModSource::Curseforge { project_id, file_id } => {
                    if *project_id == 0 || *file_id == 0 {
                        return bad(format!("mod \"{}\": curseforge projectId and fileId are required", m.id));
                    }
                    if !cf_files.insert(*file_id) {
                        return bad(format!("mod \"{}\": CurseForge file {file_id} is listed twice", m.id));
                    }
                }
                ModSource::Url { url, file_name } => {
                    if !url.starts_with("https://") {
                        return bad(format!("mod \"{}\": url must start with https://", m.id));
                    }
                    if hashes.is_empty() {
                        return bad(format!("mod \"{}\": url sources must declare hashes.sha1 or hashes.sha256", m.id));
                    }
                    if let Some(f) = file_name
                        && (f.contains('/') || f.contains('\\') || f.trim().is_empty())
                    {
                        return bad(format!("mod \"{}\": fileName must be a plain file name", m.id));
                    }
                }
                ModSource::File { path } => {
                    if safe_join(dummy, path).is_err() {
                        return bad(format!(
                            "mod \"{}\": path \"{path}\" must be a relative path inside the pack",
                            m.id
                        ));
                    }
                }
                ModSource::Local => {
                    return bad(format!("mod \"{}\": source type \"local\" is not allowed in packs", m.id));
                }
            }
            if m.required && !m.enabled_by_default {
                warnings.push(format!("mod \"{}\" is required, so enabledByDefault=false has no effect", m.id));
            }
        }
        Ok(warnings)
    }

    /// Validate that every file the manifest references actually exists in `root`.
    pub fn validate_files(&self, root: &Path) -> Result<()> {
        for rel in self.branding.local_files() {
            let p = safe_join(root, rel)?;
            if !p.is_file() {
                return Err(Error::InvalidPack(format!("branding file \"{rel}\" is missing from the pack")));
            }
        }
        for m in &self.mods {
            if let ModSource::File { path } = &m.source {
                let p = safe_join(root, path)?;
                if !p.exists() {
                    return Err(Error::InvalidPack(format!(
                        "mod \"{}\": file \"{path}\" is missing from the pack",
                        m.id
                    )));
                }
            }
        }
        Ok(())
    }
}

/// Load and validate `pack.json` from a pack folder.
pub fn load_manifest(pack_root: &Path) -> Result<(PackManifest, Vec<String>)> {
    let path = pack_root.join(PACK_MANIFEST_FILE);
    if !path.is_file() {
        return Err(Error::InvalidPack(format!("no {PACK_MANIFEST_FILE} in {}", pack_root.display())));
    }
    let manifest: PackManifest = read_json(&path)?;
    let warnings = manifest.validate()?;
    manifest.validate_files(pack_root)?;
    Ok((manifest, warnings))
}

/// Extract a `.infpack` (zip) into `dest`, refusing entries that would escape it.
/// Returns the folder that contains `pack.json` (archives zipped with one wrapping folder work too).
pub fn extract_archive(archive: &Path, dest: &Path) -> Result<PathBuf> {
    let file = fs::File::open(archive).at(archive)?;
    let mut zip = zip::ZipArchive::new(BufReader::new(file))?;
    if zip.len() > MAX_ARCHIVE_ENTRIES {
        return Err(Error::InvalidPack(format!("archive has too many entries ({})", zip.len())));
    }
    fs::create_dir_all(dest).at(dest)?;
    let mut total: u64 = 0;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i)?;
        let name = entry.name()?.into_owned();
        // Skip OS junk that commonly ends up in hand-made zips.
        if name.starts_with("__MACOSX/") || name.ends_with(".DS_Store") {
            continue;
        }
        let out = safe_join(dest, name.trim_end_matches('/'))?;
        if entry.is_dir() {
            fs::create_dir_all(&out).at(&out)?;
            continue;
        }
        if entry.is_symlink() {
            return Err(Error::UnsafePath(format!("{name} (symlink)")));
        }
        total = total.saturating_add(entry.size());
        if total > MAX_ARCHIVE_BYTES {
            return Err(Error::InvalidPack("archive expands to more than 4 GB".into()));
        }
        if let Some(parent) = out.parent() {
            fs::create_dir_all(parent).at(parent)?;
        }
        let mut w = BufWriter::new(fs::File::create(&out).at(&out)?);
        std::io::copy(&mut entry, &mut w).at(&out)?;
        w.flush().at(&out)?;
    }
    if dest.join(PACK_MANIFEST_FILE).is_file() {
        return Ok(dest.to_path_buf());
    }
    // Accept a single wrapping folder.
    let dirs: Vec<PathBuf> = fs::read_dir(dest).at(dest)?.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    if let [only] = dirs.as_slice()
        && only.join(PACK_MANIFEST_FILE).is_file()
    {
        return Ok(only.clone());
    }
    Err(Error::InvalidPack(format!("{} does not contain a {PACK_MANIFEST_FILE}", archive.display())))
}

/// Zip a pack folder into a `.infpack` archive.
pub fn write_archive(pack_root: &Path, out_file: &Path) -> Result<()> {
    // Refuse to build an archive from an invalid pack.
    load_manifest(pack_root)?;
    if let Some(parent) = out_file.parent() {
        fs::create_dir_all(parent).at(parent)?;
    }
    let tmp = out_file.with_extension("infpack.partial");
    {
        let file = fs::File::create(&tmp).at(&tmp)?;
        let mut zip = zip::ZipWriter::new(BufWriter::new(file));
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
            .large_file(false);
        // pack.json first so tools can peek at it cheaply.
        let mut files = list_files_relative(pack_root)?;
        files.retain(|f| f != PACK_MANIFEST_FILE);
        files.insert(0, PACK_MANIFEST_FILE.to_string());
        for rel in files {
            if rel.split('/').any(|part| part == ".git" || part == ".DS_Store") {
                continue;
            }
            let src = pack_root.join(&rel);
            zip.start_file(rel.as_str(), options)?;
            let mut r = BufReader::new(fs::File::open(&src).at(&src)?);
            std::io::copy(&mut r, &mut zip).at(&src)?;
        }
        zip.finish()?;
    }
    fs::rename(&tmp, out_file).at(out_file)?;
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// Pack index: a JSON list of packs anyone can host (GitHub Pages, raw GitHub, any web server).
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackIndex {
    pub format_version: u32,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub packs: Vec<PackIndexEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackIndexEntry {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub authors: Vec<String>,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub background: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    /// Latest version available at `url`.
    pub version: String,
    /// `.infpack` download (absolute, or relative to the index URL).
    pub url: String,
    #[serde(default)]
    pub sha256: Option<String>,
    #[serde(default)]
    pub website: Option<String>,
    #[serde(default)]
    pub mod_count: Option<u32>,
}

impl PackIndex {
    /// Resolve relative `url`/`icon`/`background` against the index's own URL.
    pub fn resolve_urls(&mut self, index_url: &str) {
        let Ok(base) = url::Url::parse(index_url) else { return };
        let fix = |s: &mut String| {
            if !is_url(s)
                && let Ok(u) = base.join(s)
            {
                *s = u.to_string();
            }
        };
        for p in &mut self.packs {
            fix(&mut p.url);
            if let Some(i) = p.icon.as_mut() {
                fix(i);
            }
            if let Some(b) = p.background.as_mut() {
                fix(b);
            }
        }
    }
}

/// Compare two pack versions: semver when both parse, otherwise plain inequality.
pub fn is_newer_version(candidate: &str, installed: &str) -> bool {
    match (semver::Version::parse(candidate), semver::Version::parse(installed)) {
        (Ok(a), Ok(b)) => a > b,
        _ => candidate != installed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> PackManifest {
        serde_json::from_str(
            r##"{
              "formatVersion": 1,
              "id": "hytale-infinite",
              "name": "Hytale: Infinite",
              "version": "0.1.0",
              "branding": { "accent": "#8b7bff", "logo": "branding/logo.png" },
              "mods": [
                { "id": "core", "source": { "type": "curseforge", "projectId": 1, "fileId": 2 } },
                { "id": "extra", "required": false, "enabledByDefault": false,
                  "source": { "type": "url", "url": "https://example.com/x.jar" },
                  "hashes": { "sha1": "da39a3ee5e6b4b0d3255bfef95601890afd80709" } },
                { "id": "embedded", "source": { "type": "file", "path": "mods/e.zip" } }
              ]
            }"##,
        )
        .unwrap()
    }

    #[test]
    fn parses_and_validates() {
        let m = sample();
        assert_eq!(m.overrides, "overrides");
        assert!(m.mods[0].required && m.mods[0].enabled_by_default);
        assert!(!m.mods[1].required && !m.mods[1].enabled_by_default);
        assert!(m.validate().unwrap().is_empty());
    }

    #[test]
    fn serializes_compactly() {
        let m = sample();
        let v = serde_json::to_value(&m).unwrap();
        assert!(v["mods"][0].get("required").is_none(), "defaults are omitted");
        assert_eq!(v["mods"][1]["required"], false);
        assert_eq!(v["mods"][0]["source"]["projectId"], 1);
        assert!(v.get("overrides").is_none());
        let back: PackManifest = serde_json::from_value(v).unwrap();
        assert_eq!(back, m);
    }

    #[test]
    fn rejects_bad_packs() {
        let mut m = sample();
        m.mods[1].hashes = Hashes::default();
        assert!(m.validate().is_err(), "url without hash");

        let mut m = sample();
        m.mods[2].source = ModSource::File { path: "../../evil.jar".into() };
        assert!(m.validate().is_err(), "path traversal");

        let mut m = sample();
        m.mods[1].id = "core".into();
        assert!(m.validate().is_err(), "duplicate id");

        let mut m = sample();
        m.id = "Bad Id".into();
        assert!(m.validate().is_err(), "bad pack id");

        let mut m = sample();
        m.format_version = 99;
        assert!(m.validate().is_err(), "future format");

        let mut m = sample();
        m.mods[0].source = ModSource::Local;
        assert!(m.validate().is_err(), "local source");
    }

    #[test]
    fn archive_roundtrip_and_zip_slip() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("src");
        fs::create_dir_all(src.join("branding")).unwrap();
        fs::create_dir_all(src.join("mods")).unwrap();
        fs::create_dir_all(src.join("overrides/Saves")).unwrap();
        let mut m = sample();
        m.mods.remove(1);
        fs::write(src.join(PACK_MANIFEST_FILE), serde_json::to_vec_pretty(&m).unwrap()).unwrap();
        fs::write(src.join("branding/logo.png"), b"png").unwrap();
        fs::write(src.join("mods/e.zip"), b"zip").unwrap();
        fs::write(src.join("overrides/Saves/readme.txt"), b"hi").unwrap();

        let out = dir.path().join("p.infpack");
        write_archive(&src, &out).unwrap();
        let root = extract_archive(&out, &dir.path().join("x")).unwrap();
        let (loaded, _) = load_manifest(&root).unwrap();
        assert_eq!(loaded, m);
        assert!(root.join("overrides/Saves/readme.txt").is_file());

        // A hostile archive must not write outside the destination.
        let evil = dir.path().join("evil.infpack");
        {
            let f = fs::File::create(&evil).unwrap();
            let mut z = zip::ZipWriter::new(f);
            z.start_file("../escape.txt", zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(b"x").unwrap();
            z.finish().unwrap();
        }
        assert!(extract_archive(&evil, &dir.path().join("y")).is_err());
        assert!(!dir.path().join("escape.txt").exists());
    }

    #[test]
    fn index_relative_urls() {
        let mut idx: PackIndex = serde_json::from_str(
            r#"{"formatVersion":1,"packs":[{"id":"a","name":"A","version":"1.0.0","url":"packs/a-1.0.0.infpack","icon":"icons/a.png"}]}"#,
        )
        .unwrap();
        idx.resolve_urls("https://example.com/infinite/index.json");
        assert_eq!(idx.packs[0].url, "https://example.com/infinite/packs/a-1.0.0.infpack");
        assert_eq!(idx.packs[0].icon.as_deref(), Some("https://example.com/infinite/icons/a.png"));
    }

    #[test]
    fn version_compare() {
        assert!(is_newer_version("1.10.0", "1.9.0"));
        assert!(!is_newer_version("1.0.0", "1.0.0"));
        assert!(is_newer_version("beta-2", "beta-1"));
    }
}
