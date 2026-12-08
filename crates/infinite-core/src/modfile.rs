//! Reading metadata from Hytale mod files.
//!
//! Hytale mods are plugin jars (`.jar`), asset packs (`.zip`) or unpacked folders. Each carries a
//! `manifest.json` at its root with PascalCase keys such as `Group`, `Name`, `Version`,
//! `Authors`, `Dependencies`. Community docs disagree on some details, so parsing is lenient.

use std::fs;
use std::io::{BufReader, Read};
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;

const MANIFEST: &str = "manifest.json";
const MAX_MANIFEST_BYTES: u64 = 1024 * 1024;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ModMetadata {
    pub group: Option<String>,
    pub name: Option<String>,
    pub version: Option<String>,
    pub description: Option<String>,
    pub authors: Vec<String>,
    pub website: Option<String>,
    pub server_version: Option<String>,
    /// `Group:Name` identifiers of required mods.
    pub dependencies: Vec<String>,
    pub optional_dependencies: Vec<String>,
    pub includes_asset_pack: bool,
    /// Has a `Main` class, i.e. a Java plugin.
    pub is_plugin: bool,
}

impl ModMetadata {
    /// `Group:Name`, the identifier Hytale uses for a mod.
    pub fn hytale_id(&self) -> Option<String> {
        match (&self.group, &self.name) {
            (Some(g), Some(n)) => Some(format!("{g}:{n}")),
            (None, Some(n)) => Some(n.clone()),
            _ => None,
        }
    }
}

/// Does this path look like something Hytale would load from a `Mods` folder?
pub fn is_mod_candidate(path: &Path) -> bool {
    if path.is_dir() {
        return path.join(MANIFEST).is_file();
    }
    matches!(
        path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).as_deref(),
        Some("jar") | Some("zip")
    )
}

/// Read and parse the mod's `manifest.json`, if it has one.
pub fn read_metadata(path: &Path) -> Option<ModMetadata> {
    let value = if path.is_dir() {
        let bytes = fs::read(path.join(MANIFEST)).ok()?;
        parse_json(&bytes)?
    } else {
        read_zip_manifest(path)?
    };
    Some(parse_manifest(&value))
}

fn parse_json(bytes: &[u8]) -> Option<Value> {
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    serde_json::from_slice(bytes).ok()
}

fn read_zip_manifest(path: &Path) -> Option<Value> {
    let file = fs::File::open(path).ok()?;
    let mut zip = zip::ZipArchive::new(BufReader::new(file)).ok()?;
    let name =
        zip.file_names().filter_map(|n| n.ok()).find(|n| n.eq_ignore_ascii_case(MANIFEST)).map(|n| n.into_owned())?;
    let entry = zip.by_name(&name).ok()?;
    if entry.size() > MAX_MANIFEST_BYTES {
        return None;
    }
    let mut bytes = Vec::with_capacity(entry.size() as usize);
    entry.take(MAX_MANIFEST_BYTES).read_to_end(&mut bytes).ok()?;
    parse_json(&bytes)
}

fn field<'a>(v: &'a Value, keys: &[&str]) -> Option<&'a Value> {
    keys.iter().find_map(|k| v.get(*k)).filter(|x| !x.is_null())
}

fn string_field(v: &Value, keys: &[&str]) -> Option<String> {
    field(v, keys).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).map(str::to_string)
}

fn id_list(v: Option<&Value>) -> Vec<String> {
    match v {
        // {"Group:Name": "*"} or {"Group:Name": ">=1.0"}
        Some(Value::Object(map)) => map.keys().cloned().collect(),
        // ["Group:Name", ...] or [{"Id": "Group:Name"}]
        Some(Value::Array(items)) => items
            .iter()
            .filter_map(|i| match i {
                Value::String(s) => Some(s.clone()),
                Value::Object(_) => string_field(i, &["Id", "id", "Name", "name"]),
                _ => None,
            })
            .collect(),
        Some(Value::String(s)) if !s.is_empty() => vec![s.clone()],
        _ => Vec::new(),
    }
}

/// Lenient manifest parsing (PascalCase per Hytale convention, camelCase accepted too).
pub fn parse_manifest(v: &Value) -> ModMetadata {
    let authors = match field(v, &["Authors", "authors"]) {
        Some(Value::Array(items)) => items
            .iter()
            .filter_map(|a| match a {
                Value::String(s) => Some(s.trim().to_string()),
                Value::Object(_) => string_field(a, &["Name", "name"]),
                _ => None,
            })
            .filter(|s| !s.is_empty())
            .collect(),
        _ => string_field(v, &["Author", "author"]).into_iter().collect(),
    };
    ModMetadata {
        group: string_field(v, &["Group", "group"]),
        name: string_field(v, &["Name", "name"]),
        version: string_field(v, &["Version", "version"]),
        description: string_field(v, &["Description", "description"]),
        authors,
        website: string_field(v, &["Website", "website", "Url", "url"]),
        server_version: string_field(v, &["ServerVersion", "serverVersion", "TargetServerVersion"]),
        dependencies: id_list(field(v, &["Dependencies", "dependencies"])),
        optional_dependencies: id_list(field(v, &["OptionalDependencies", "optionalDependencies"])),
        includes_asset_pack: field(v, &["IncludesAssetPack", "includesAssetPack"])
            .and_then(Value::as_bool)
            .unwrap_or(false),
        is_plugin: string_field(v, &["Main", "main"]).is_some(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn parses_pascal_case_manifest() {
        let v: Value = serde_json::from_str(
            r#"{
              "Group": "Infinite", "Name": "Core", "Version": "1.2.0",
              "Description": "Core systems",
              "Authors": [{"Name": "Ada"}, "Bob"],
              "Dependencies": {"Hytale:Builtin": "*"},
              "OptionalDependencies": ["Other:Thing"],
              "IncludesAssetPack": true,
              "Main": "gg.infinite.Core"
            }"#,
        )
        .unwrap();
        let m = parse_manifest(&v);
        assert_eq!(m.hytale_id().as_deref(), Some("Infinite:Core"));
        assert_eq!(m.version.as_deref(), Some("1.2.0"));
        assert_eq!(m.authors, vec!["Ada", "Bob"]);
        assert_eq!(m.dependencies, vec!["Hytale:Builtin"]);
        assert_eq!(m.optional_dependencies, vec!["Other:Thing"]);
        assert!(m.includes_asset_pack);
        assert!(m.is_plugin);
    }

    #[test]
    fn reads_manifest_from_jar() {
        let dir = tempfile::tempdir().unwrap();
        let jar = dir.path().join("mod.jar");
        {
            let f = fs::File::create(&jar).unwrap();
            let mut z = zip::ZipWriter::new(f);
            z.start_file("manifest.json", zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(br#"{"Group":"G","Name":"N","Version":"0.1.0"}"#).unwrap();
            z.finish().unwrap();
        }
        assert!(is_mod_candidate(&jar));
        let m = read_metadata(&jar).unwrap();
        assert_eq!(m.hytale_id().as_deref(), Some("G:N"));
    }
}
