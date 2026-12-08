//! `infinite-pack`: command-line tools for pack makers.
//!
//! ```text
//! infinite-pack validate <pack-folder>
//! infinite-pack build <pack-folder> [-o <file.infpack>]
//! infinite-pack index-entry <file.infpack | pack.json> --url <download-url>
//! ```
//!
//! The same checks run when the launcher installs a pack, so a pack that passes `validate`
//! installs cleanly (apart from download problems).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use infinite_core::fsutil::{hash_file, read_json};
use infinite_core::pack::{self, PACK_FILE_EXTENSION, PACK_MANIFEST_FILE, PackIndexEntry, PackManifest, is_url};

const USAGE: &str = "\
infinite-pack: tools for Hytale: Infinite pack makers

USAGE:
    infinite-pack validate <pack-folder>
        Check pack.json and the files it references.

    infinite-pack build <pack-folder> [-o <file.infpack>]
        Validate, then zip the pack into a .infpack (default: <id>-<version>.infpack).

    infinite-pack index-entry <file.infpack | pack.json> --url <download-url>
        Print a pack index entry (with the file's sha256) to paste into index.json.

See docs/PACK_FORMAT.md for the pack format.";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(msg) => {
            eprintln!("error: {msg}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: &[String]) -> Result<(), String> {
    let Some(cmd) = args.first() else {
        println!("{USAGE}");
        return Ok(());
    };
    let rest = &args[1..];
    match cmd.as_str() {
        "validate" => validate(rest),
        "build" => build(rest),
        "index-entry" => index_entry(rest),
        "-h" | "--help" | "help" => {
            println!("{USAGE}");
            Ok(())
        }
        other => Err(format!("unknown command \"{other}\" (try --help)")),
    }
}

/// Positional arguments plus `-x value` / `--name value` options.
struct Args {
    positional: Vec<String>,
    options: Vec<(String, String)>,
}

impl Args {
    fn parse(args: &[String]) -> Result<Self, String> {
        let mut positional = Vec::new();
        let mut options = Vec::new();
        let mut it = args.iter();
        while let Some(a) = it.next() {
            if a.starts_with('-') {
                let value = it.next().ok_or_else(|| format!("{a} needs a value"))?;
                options.push((a.clone(), value.clone()));
            } else {
                positional.push(a.clone());
            }
        }
        Ok(Self { positional, options })
    }

    fn option(&self, names: &[&str]) -> Option<&str> {
        self.options.iter().find(|(k, _)| names.contains(&k.as_str())).map(|(_, v)| v.as_str())
    }

    fn one_path(&self, what: &str) -> Result<PathBuf, String> {
        match self.positional.as_slice() {
            [p] => Ok(PathBuf::from(p)),
            [] => Err(format!("missing {what}")),
            _ => Err(format!("expected one {what}")),
        }
    }
}

fn load(dir: &Path) -> Result<(PackManifest, Vec<String>), String> {
    pack::load_manifest(dir).map_err(|e| e.to_string())
}

fn print_warnings(warnings: &[String]) {
    for w in warnings {
        eprintln!("warning: {w}");
    }
}

fn validate(args: &[String]) -> Result<(), String> {
    let args = Args::parse(args)?;
    let dir = args.one_path("pack folder")?;
    let (manifest, warnings) = load(&dir)?;
    print_warnings(&warnings);
    let required = manifest.mods.iter().filter(|m| m.required).count();
    println!(
        "OK: {} {} ({} mods: {} required, {} optional)",
        manifest.name,
        manifest.version,
        manifest.mods.len(),
        required,
        manifest.mods.len() - required
    );
    Ok(())
}

fn build(args: &[String]) -> Result<(), String> {
    let args = Args::parse(args)?;
    let dir = args.one_path("pack folder")?;
    let (manifest, warnings) = load(&dir)?;
    print_warnings(&warnings);
    let out = match args.option(&["-o", "--out"]) {
        Some(p) => PathBuf::from(p),
        None => PathBuf::from(format!("{}-{}.{PACK_FILE_EXTENSION}", manifest.id, manifest.version)),
    };
    pack::write_archive(&dir, &out).map_err(|e| e.to_string())?;
    let hashes = hash_file(&out).map_err(|e| e.to_string())?;
    println!("Built {}", out.display());
    println!("  size    {} bytes", hashes.size);
    println!("  sha256  {}", hashes.sha256);
    Ok(())
}

fn index_entry(args: &[String]) -> Result<(), String> {
    let args = Args::parse(args)?;
    let file = args.one_path("pack file")?;
    let url = args.option(&["--url", "-u"]).ok_or("missing --url <download-url>")?;
    if !url.starts_with("https://") {
        return Err("--url must be an https:// URL".into());
    }

    let manifest = if file.extension().is_some_and(|e| e.eq_ignore_ascii_case("json")) {
        let m: PackManifest = read_json(&file).map_err(|e| e.to_string())?;
        print_warnings(&m.validate().map_err(|e| e.to_string())?);
        m
    } else {
        // Read pack.json from the archive by extracting it to a scratch folder.
        let scratch = std::env::temp_dir().join(format!("infinite-pack-{}", std::process::id()));
        let result = pack::extract_archive(&file, &scratch)
            .map_err(|e| e.to_string())
            .and_then(|root| read_json::<PackManifest>(&root.join(PACK_MANIFEST_FILE)).map_err(|e| e.to_string()));
        let _ = fs::remove_dir_all(&scratch);
        result?
    };

    let hashes = hash_file(&file).map_err(|e| e.to_string())?;
    let web = |s: &Option<String>| s.clone().filter(|v| is_url(v));
    let entry = PackIndexEntry {
        id: manifest.id.clone(),
        name: manifest.name.clone(),
        summary: manifest.summary.clone(),
        authors: manifest.authors.clone(),
        icon: web(&manifest.branding.icon),
        background: web(&manifest.branding.background),
        tags: Vec::new(),
        version: manifest.version.clone(),
        url: url.to_string(),
        sha256: Some(hashes.sha256),
        website: web(&manifest.links.website),
        mod_count: Some(manifest.mods.len() as u32),
    };
    println!("{}", serde_json::to_string_pretty(&entry).map_err(|e| e.to_string())?);
    Ok(())
}
