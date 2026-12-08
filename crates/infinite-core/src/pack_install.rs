//! Installing and updating packs, adding CurseForge mods, exporting instances as packs.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use futures_util::stream::{self, StreamExt};
use serde::{Deserialize, Serialize};

use crate::curseforge::{CfFile, CfMod, CurseForge, RELATION_REQUIRED};
use crate::download::{self, DownloadRequest};
use crate::error::{Error, IoContext, Result};
use crate::fsutil::{
    copy_dir_all, hash_file, list_files_relative, now_unix, read_json, remove_path, safe_join, slugify,
    write_json_pretty,
};
use crate::instance::{
    InstalledMod, InstalledPack, Instance, InstanceStore, ModOrigin, PackOrigin, curseforge_mod_key, pack_mod_key,
};
use crate::modfile;
use crate::pack::{
    DEFAULT_OVERRIDES_DIR, Hashes, ModSource, PACK_MANIFEST_FILE, PackIndex, PackLinks, PackManifest, PackMod,
    extract_archive, is_url, is_valid_id, load_manifest, write_archive,
};
use crate::paths::AppPaths;
use crate::progress::{Progress, ProgressUpdate};

pub struct InstallContext<'a> {
    pub paths: &'a AppPaths,
    pub store: &'a InstanceStore,
    pub http: &'a reqwest::Client,
    pub curseforge: Option<&'a CurseForge>,
    pub progress: &'a dyn Progress,
    pub concurrency: usize,
    /// Task id carried in progress updates.
    pub task: String,
}

impl InstallContext<'_> {
    fn report(
        &self,
        stage: &str,
        message: impl Into<String>,
        done: u64,
        total: u64,
        bytes_done: u64,
        bytes_total: u64,
    ) {
        self.progress.report(ProgressUpdate {
            task: self.task.clone(),
            stage: stage.to_string(),
            message: message.into(),
            done,
            total,
            bytes_done,
            bytes_total,
        });
    }

    fn curseforge(&self) -> Result<&CurseForge> {
        self.curseforge.ok_or(Error::CurseForgeKeyMissing)
    }
}

/// A mod the player has to download from the CurseForge website themselves, because its author
/// doesn't allow third-party downloads.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ManualDownload {
    pub mod_key: String,
    pub name: String,
    pub file_name: String,
    pub page_url: String,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallReport {
    pub instance_id: String,
    pub pack_version: Option<String>,
    pub added: Vec<String>,
    pub updated: Vec<String>,
    pub removed: Vec<String>,
    pub unchanged: usize,
    /// Override files skipped because the player changed them.
    pub kept_user_files: Vec<String>,
    pub manual_downloads: Vec<ManualDownload>,
    pub warnings: Vec<String>,
}

// ---------------------------------------------------------------------------------------------
// Staging: turn any pack origin into a local folder with a validated pack.json
// ---------------------------------------------------------------------------------------------

pub struct StagedPack {
    pub root: PathBuf,
    pub manifest: PackManifest,
    pub warnings: Vec<String>,
    temp: Option<PathBuf>,
}

impl Drop for StagedPack {
    fn drop(&mut self) {
        if let Some(t) = self.temp.take() {
            let _ = fs::remove_dir_all(t);
        }
    }
}

fn is_zip(path: &Path) -> bool {
    let mut magic = [0u8; 4];
    fs::File::open(path).and_then(|mut f| f.read_exact(&mut magic)).map(|_| magic == *b"PK\x03\x04").unwrap_or(false)
}

pub async fn stage_pack(
    http: &reqwest::Client,
    paths: &AppPaths,
    origin: &PackOrigin,
    expected_sha256: Option<&str>,
) -> Result<StagedPack> {
    match origin {
        PackOrigin::Folder { path } => {
            let (manifest, warnings) = load_manifest(path)?;
            Ok(StagedPack { root: path.clone(), manifest, warnings, temp: None })
        }
        PackOrigin::Archive { path } => {
            let temp = paths.temp().join(format!("pack-{}", uuid::Uuid::new_v4().simple()));
            let mut staged = StagedPack {
                root: PathBuf::new(),
                manifest: PackManifest::new("pending", "pending", "0"),
                warnings: Vec::new(),
                temp: Some(temp.clone()),
            };
            staged.root = extract_archive(path, &temp)?;
            let (manifest, warnings) = load_manifest(&staged.root)?;
            staged.manifest = manifest;
            staged.warnings = warnings;
            Ok(staged)
        }
        PackOrigin::Url { url } => {
            if !is_url(url) {
                return Err(Error::InvalidPack(format!("\"{url}\" is not an http(s) URL")));
            }
            let temp = paths.temp().join(format!("pack-{}", uuid::Uuid::new_v4().simple()));
            let mut staged = StagedPack {
                root: temp.join("pack"),
                manifest: PackManifest::new("pending", "pending", "0"),
                warnings: Vec::new(),
                temp: Some(temp.clone()),
            };
            let file = temp.join("download");
            download::download_file(http, url, &file, expected_sha256).await?;
            if is_zip(&file) {
                staged.root = extract_archive(&file, &temp.join("pack"))?;
                let (manifest, warnings) = load_manifest(&staged.root)?;
                staged.manifest = manifest;
                staged.warnings = warnings;
            } else {
                // A bare pack.json: relative branding paths become URLs next to it.
                let mut manifest: PackManifest = read_json(&file)?;
                let warnings = manifest.validate()?;
                if manifest.mods.iter().any(|m| matches!(m.source, ModSource::File { .. })) {
                    return Err(Error::InvalidPack(
                        "a bare pack.json can't reference files inside a pack; publish a .infpack instead".into(),
                    ));
                }
                if let Ok(base) = url::Url::parse(url) {
                    for img in
                        [&mut manifest.branding.logo, &mut manifest.branding.background, &mut manifest.branding.icon]
                    {
                        if let Some(v) = img.as_mut()
                            && !is_url(v)
                            && let Ok(abs) = base.join(v)
                        {
                            *v = abs.to_string();
                        }
                    }
                }
                fs::create_dir_all(&staged.root).at(&staged.root)?;
                write_json_pretty(&staged.root.join(PACK_MANIFEST_FILE), &manifest)?;
                staged.manifest = manifest;
                staged.warnings = warnings;
            }
            Ok(staged)
        }
    }
}

/// Fetch a pack index from a URL (or a local file path, for development).
pub async fn fetch_index(http: &reqwest::Client, location: &str) -> Result<PackIndex> {
    let mut index: PackIndex =
        if is_url(location) { download::get_json(http, location).await? } else { read_json(Path::new(location))? };
    if index.format_version > crate::pack::PACK_FORMAT_VERSION {
        return Err(Error::InvalidPack(format!(
            "pack index format {} is newer than this launcher supports",
            index.format_version
        )));
    }
    if is_url(location) {
        index.resolve_urls(location);
    }
    Ok(index)
}

// ---------------------------------------------------------------------------------------------
// Applying a pack to an instance
// ---------------------------------------------------------------------------------------------

enum Fetch {
    Download(DownloadRequest),
    Copy(PathBuf),
    Manual(String),
}

struct Planned {
    pack_mod: PackMod,
    key: String,
    file_name: String,
    name: String,
    version: Option<String>,
    description: Option<String>,
    authors: Vec<String>,
    icon_url: Option<String>,
    website: Option<String>,
    hashes: Hashes,
    size: Option<u64>,
    fetch: Fetch,
}

fn file_name_from_url(url: &str) -> Option<String> {
    url::Url::parse(url).ok()?.path_segments()?.next_back().filter(|s| !s.is_empty()).map(str::to_string)
}

fn plan_mod(
    pm: &PackMod,
    pack_root: &Path,
    cf_files: &HashMap<u64, CfFile>,
    cf_mods: &HashMap<u64, CfMod>,
) -> Result<Planned> {
    let hashes = pm.hashes.normalized();
    let mut planned = Planned {
        pack_mod: pm.clone(),
        key: pack_mod_key(&pm.id),
        file_name: String::new(),
        name: pm.name.clone().unwrap_or_else(|| pm.id.clone()),
        version: None,
        description: pm.description.clone(),
        authors: Vec::new(),
        icon_url: None,
        website: None,
        hashes: hashes.clone(),
        size: pm.size,
        fetch: Fetch::Manual(String::new()),
    };
    match &pm.source {
        ModSource::Curseforge { project_id, file_id } => {
            let file = cf_files.get(file_id).ok_or_else(|| {
                Error::InvalidPack(format!(
                    "mod \"{}\": CurseForge file {file_id} was not found (it may have been removed by its author)",
                    pm.id
                ))
            })?;
            if file.mod_id != 0 && file.mod_id != *project_id {
                return Err(Error::InvalidPack(format!(
                    "mod \"{}\": CurseForge file {file_id} belongs to project {}, not {project_id}",
                    pm.id, file.mod_id
                )));
            }
            let cf_mod = cf_mods.get(project_id);
            if planned.hashes.sha1.is_none() {
                planned.hashes.sha1 = file.sha1();
            }
            if pm.name.is_none() {
                planned.name = cf_mod.map(|m| m.name.clone()).unwrap_or_else(|| file.display_name.clone());
            }
            planned.file_name = file.file_name.clone();
            planned.version = Some(file.display_name.clone()).filter(|s| !s.is_empty());
            planned.size = Some(file.file_length);
            if let Some(m) = cf_mod {
                if planned.description.is_none() && !m.summary.is_empty() {
                    planned.description = Some(m.summary.clone());
                }
                planned.authors = m.author_names();
                planned.icon_url = m.icon_url();
                planned.website = Some(m.page_url());
            }
            planned.fetch = match &file.download_url {
                Some(url) => Fetch::Download(DownloadRequest {
                    url: url.clone(),
                    hashes: planned.hashes.clone(),
                    size: Some(file.file_length),
                    label: planned.name.clone(),
                }),
                None => Fetch::Manual(
                    cf_mod
                        .map(|m| m.file_page_url(*file_id))
                        .unwrap_or_else(|| format!("https://www.curseforge.com/projects/{project_id}")),
                ),
            };
        }
        ModSource::Url { url, file_name } => {
            planned.file_name =
                file_name.clone().or_else(|| file_name_from_url(url)).unwrap_or_else(|| format!("{}.jar", pm.id));
            planned.fetch = Fetch::Download(DownloadRequest {
                url: url.clone(),
                hashes: planned.hashes.clone(),
                size: pm.size,
                label: planned.name.clone(),
            });
        }
        ModSource::File { path } => {
            let src = safe_join(pack_root, path)?;
            planned.file_name = src
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .ok_or_else(|| Error::InvalidPack(format!("mod \"{}\": bad path {path}", pm.id)))?;
            planned.fetch = Fetch::Copy(src);
        }
        ModSource::Local => {
            return Err(Error::InvalidPack(format!("mod \"{}\": local sources are not allowed in packs", pm.id)));
        }
    }
    Ok(planned)
}

/// Is the installed copy of a pack mod still what the manifest asks for?
fn is_unchanged(store: &InstanceStore, inst: &Instance, old: &InstalledMod, pm: &PackMod, pack_root: &Path) -> bool {
    if old.source != pm.source || !store.mod_file_path(&inst.id, old).exists() {
        return false;
    }
    let wanted = pm.hashes.normalized();
    match (&pm.source, old.sha1.as_deref()) {
        // Same path inside the pack doesn't mean same content: compare hashes.
        (ModSource::File { path }, Some(old_sha1)) => safe_join(pack_root, path)
            .ok()
            .filter(|p| p.is_file())
            .and_then(|p| hash_file(&p).ok())
            .map(|h| h.sha1 == old_sha1)
            .unwrap_or(true),
        (_, Some(old_sha1)) => wanted.sha1.as_deref().is_none_or(|w| w == old_sha1),
        _ => true,
    }
}

/// Install or update `manifest` into `inst`. Downloads happen before anything in the instance is
/// touched, so a failed download leaves the instance as it was.
pub async fn apply_pack(
    ctx: &InstallContext<'_>,
    inst: &mut Instance,
    pack_root: &Path,
    manifest: &PackManifest,
    origin: Option<PackOrigin>,
) -> Result<InstallReport> {
    let mut report = InstallReport {
        instance_id: inst.id.clone(),
        pack_version: Some(manifest.version.clone()),
        warnings: manifest.validate()?,
        ..Default::default()
    };
    manifest.validate_files(pack_root)?;
    let total_mods = manifest.mods.len() as u64;
    ctx.report("resolving", format!("Resolving {total_mods} mods"), 0, total_mods, 0, 0);

    let existing: HashMap<String, InstalledMod> =
        inst.mods.iter().filter(|m| m.origin == ModOrigin::Pack).map(|m| (m.key.clone(), m.clone())).collect();

    let (unchanged, changed): (Vec<&PackMod>, Vec<&PackMod>) = manifest.mods.iter().partition(|pm| {
        existing.get(&pack_mod_key(&pm.id)).is_some_and(|old| is_unchanged(ctx.store, inst, old, pm, pack_root))
    });

    // Look up CurseForge files in two batch requests.
    let mut cf_files = HashMap::new();
    let mut cf_mods = HashMap::new();
    let cf_needed: Vec<(u64, u64)> = changed
        .iter()
        .filter_map(|pm| match pm.source {
            ModSource::Curseforge { project_id, file_id } => Some((project_id, file_id)),
            _ => None,
        })
        .collect();
    if !cf_needed.is_empty() {
        let cf = ctx.curseforge()?;
        let file_ids: Vec<u64> = cf_needed.iter().map(|(_, f)| *f).collect();
        let mut project_ids: Vec<u64> = cf_needed.iter().map(|(p, _)| *p).collect();
        project_ids.sort_unstable();
        project_ids.dedup();
        cf_files = cf.files_by_id(&file_ids).await?;
        cf_mods = cf.mods_by_id(&project_ids).await?;
    }
    let plans = changed.iter().map(|pm| plan_mod(pm, pack_root, &cf_files, &cf_mods)).collect::<Result<Vec<_>>>()?;

    // Download everything first.
    let cache = ctx.paths.file_cache();
    let downloads: Vec<(usize, DownloadRequest)> = plans
        .iter()
        .enumerate()
        .filter_map(|(i, p)| match &p.fetch {
            Fetch::Download(r) => Some((i, r.clone())),
            _ => None,
        })
        .collect();
    let files_total = downloads.len() as u64;
    let bytes_total: u64 = downloads.iter().map(|(_, r)| r.size.unwrap_or(0)).sum();
    let bytes_done = Arc::new(AtomicU64::new(0));
    let files_done = Arc::new(AtomicU64::new(0));
    if files_total > 0 {
        ctx.report("downloading", format!("Downloading {files_total} files"), 0, files_total, 0, bytes_total);
    }
    let results: Vec<(usize, Result<PathBuf>)> = stream::iter(downloads.into_iter().map(|(i, req)| {
        let bytes_done = bytes_done.clone();
        let files_done = files_done.clone();
        let cache = cache.clone();
        async move {
            let label = req.label.clone();
            let on_bytes = |n: u64| {
                let b = bytes_done.fetch_add(n, Ordering::Relaxed) + n;
                ctx.report(
                    "downloading",
                    format!("Downloading {label}"),
                    files_done.load(Ordering::Relaxed),
                    files_total,
                    b,
                    bytes_total,
                );
            };
            let r = download::fetch_to_cache(ctx.http, &cache, &req, &on_bytes).await;
            let f = files_done.fetch_add(1, Ordering::Relaxed) + 1;
            ctx.report(
                "downloading",
                format!("Downloaded {label}"),
                f,
                files_total,
                bytes_done.load(Ordering::Relaxed),
                bytes_total,
            );
            (i, r)
        }
    }))
    .buffer_unordered(ctx.concurrency.max(1))
    .collect()
    .await;
    let mut cached: HashMap<usize, PathBuf> = HashMap::new();
    for (i, r) in results {
        cached.insert(i, r?);
    }

    // Now change the instance.
    let plan_count = plans.len() as u64;
    for (i, plan) in plans.into_iter().enumerate() {
        ctx.report("installing", format!("Installing {}", plan.name), i as u64, plan_count, 0, 0);
        let old = existing.get(&plan.key);
        let enabled = plan.pack_mod.required || old.map(|o| o.enabled).unwrap_or(plan.pack_mod.enabled_by_default);
        if let Some(o) = old {
            ctx.store.remove_mod_files(&inst.id, &o.file_name)?;
        }
        inst.mods.retain(|m| m.key != plan.key);
        let file_name = InstanceStore::unique_file_name(inst, &plan.file_name, &plan.key);
        let mut sha1 = plan.hashes.sha1.clone();
        let mut size = plan.size;
        let placed = match &plan.fetch {
            Fetch::Download(_) => Some(ctx.store.place_mod_file(&inst.id, &cached[&i], &file_name, enabled)?),
            Fetch::Copy(src) => {
                let p = ctx.store.place_mod_file(&inst.id, src, &file_name, enabled)?;
                if p.is_file() {
                    let h = hash_file(&p)?;
                    if let Some(want) = plan.hashes.sha1.as_deref()
                        && want != h.sha1
                    {
                        return Err(Error::HashMismatch {
                            file: plan.name.clone(),
                            algo: "sha1",
                            expected: want.to_string(),
                            actual: h.sha1,
                        });
                    }
                    sha1 = Some(h.sha1);
                    size = Some(h.size);
                }
                Some(p)
            }
            Fetch::Manual(page_url) => match download::cached_file(&cache, &plan.hashes) {
                Some(c) => Some(ctx.store.place_mod_file(&inst.id, &c, &file_name, enabled)?),
                None => {
                    report.manual_downloads.push(ManualDownload {
                        mod_key: plan.key.clone(),
                        name: plan.name.clone(),
                        file_name: file_name.clone(),
                        page_url: page_url.clone(),
                    });
                    None
                }
            },
        };
        let meta = placed.as_deref().and_then(modfile::read_metadata).unwrap_or_default();
        let hytale_id = meta.hytale_id();
        inst.mods.push(InstalledMod {
            key: plan.key.clone(),
            file_name,
            enabled,
            origin: ModOrigin::Pack,
            required: plan.pack_mod.required,
            source: plan.pack_mod.source.clone(),
            name: plan.name.clone(),
            version: plan.version.or(meta.version),
            category: plan.pack_mod.category.clone(),
            description: plan.description.or(meta.description),
            authors: if plan.authors.is_empty() { meta.authors } else { plan.authors },
            hytale_id,
            icon_url: plan.icon_url,
            website: plan.website.or(meta.website),
            sha1,
            size,
        });
        if old.is_some() {
            report.updated.push(plan.name);
        } else {
            report.added.push(plan.name);
        }
    }

    // Unchanged mods: refresh pack-controlled metadata, re-enable newly required ones.
    for pm in &unchanged {
        let key = pack_mod_key(&pm.id);
        if let Some(idx) = inst.mods.iter().position(|m| m.key == key) {
            {
                let m = &mut inst.mods[idx];
                m.required = pm.required;
                if pm.category.is_some() {
                    m.category = pm.category.clone();
                }
                if let Some(n) = &pm.name {
                    m.name = n.clone();
                }
                if pm.description.is_some() {
                    m.description = pm.description.clone();
                }
            }
            if pm.required && !inst.mods[idx].enabled {
                ctx.store.relocate_mod(inst, idx, true)?;
            }
        }
    }
    report.unchanged = unchanged.len();

    // Mods the pack dropped.
    let wanted: HashSet<String> = manifest.mods.iter().map(|m| pack_mod_key(&m.id)).collect();
    let (gone, kept): (Vec<InstalledMod>, Vec<InstalledMod>) = std::mem::take(&mut inst.mods)
        .into_iter()
        .partition(|m| m.origin == ModOrigin::Pack && !wanted.contains(&m.key));
    inst.mods = kept;
    for m in gone {
        ctx.store.remove_mod_files(&inst.id, &m.file_name)?;
        report.removed.push(m.name);
    }

    ctx.report("installing", "Applying configs", plan_count, plan_count, 0, 0);
    apply_overrides(ctx.store, inst, pack_root, manifest, &mut report)?;
    store_pack_files(ctx.store, inst, pack_root, manifest)?;

    inst.pack = Some(InstalledPack {
        id: manifest.id.clone(),
        name: manifest.name.clone(),
        version: manifest.version.clone(),
        origin,
        installed_at: now_unix(),
    });
    ctx.store.save(inst)?;
    ctx.report("done", format!("{} {} installed", manifest.name, manifest.version), plan_count, plan_count, 0, 0);
    Ok(report)
}

/// Copy `overrides/` into UserData. Files the player edited since we last wrote them are kept.
fn apply_overrides(
    store: &InstanceStore,
    inst: &mut Instance,
    pack_root: &Path,
    manifest: &PackManifest,
    report: &mut InstallReport,
) -> Result<()> {
    let src_root = safe_join(pack_root, &manifest.overrides)?;
    if !src_root.is_dir() {
        return Ok(());
    }
    let user_data = store.user_data_dir(&inst.id);
    for rel in list_files_relative(&src_root)? {
        let src = src_root.join(&rel);
        let dst = safe_join(&user_data, &rel)?;
        let new_sha1 = hash_file(&src)?.sha1;
        if dst.is_file() {
            let current = hash_file(&dst)?.sha1;
            if current == new_sha1 {
                inst.override_files.insert(rel, new_sha1);
                continue;
            }
            let written_by_us = inst.override_files.get(&rel).is_some_and(|w| *w == current);
            if !written_by_us {
                report.kept_user_files.push(rel);
                continue;
            }
        } else if dst.exists() {
            report.kept_user_files.push(rel);
            continue;
        }
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent).at(parent)?;
        }
        fs::copy(&src, &dst).at(&dst)?;
        inst.override_files.insert(rel, new_sha1);
    }
    Ok(())
}

/// Keep a copy of pack.json and the branding images with the instance.
fn store_pack_files(store: &InstanceStore, inst: &Instance, pack_root: &Path, manifest: &PackManifest) -> Result<()> {
    let dir = store.pack_dir(&inst.id);
    let staging = store.dir(&inst.id).join("pack.new");
    remove_path(&staging)?;
    fs::create_dir_all(&staging).at(&staging)?;
    write_json_pretty(&staging.join(PACK_MANIFEST_FILE), manifest)?;
    for rel in manifest.branding.local_files() {
        let src = safe_join(pack_root, rel)?;
        let dst = safe_join(&staging, rel)?;
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent).at(parent)?;
        }
        fs::copy(&src, &dst).at(&dst)?;
    }
    remove_path(&dir)?;
    fs::rename(&staging, &dir).at(&dir)?;
    Ok(())
}

/// Create a new instance from a pack.
pub async fn install_new_instance(
    ctx: &InstallContext<'_>,
    origin: PackOrigin,
    name: Option<String>,
    expected_sha256: Option<String>,
) -> Result<(Instance, InstallReport)> {
    ctx.report("resolving", "Fetching pack", 0, 0, 0, 0);
    let staged = stage_pack(ctx.http, ctx.paths, &origin, expected_sha256.as_deref()).await?;
    let display = name.filter(|n| !n.trim().is_empty()).unwrap_or_else(|| staged.manifest.name.clone());
    let mut inst = ctx.store.create(&display)?;
    match apply_pack(ctx, &mut inst, &staged.root, &staged.manifest, Some(origin)).await {
        Ok(mut report) => {
            report.warnings.extend(staged.warnings.iter().cloned());
            Ok((inst, report))
        }
        Err(e) => {
            let _ = ctx.store.delete(&inst.id);
            Err(e)
        }
    }
}

/// Update an instance from its recorded pack origin (or a new one).
pub async fn update_instance(
    ctx: &InstallContext<'_>,
    inst: &mut Instance,
    origin: Option<PackOrigin>,
    expected_sha256: Option<String>,
) -> Result<InstallReport> {
    let origin = origin
        .or_else(|| inst.pack.as_ref().and_then(|p| p.origin.clone()))
        .ok_or_else(|| Error::other("This instance has no pack to update from"))?;
    ctx.report("resolving", "Fetching pack", 0, 0, 0, 0);
    let staged = stage_pack(ctx.http, ctx.paths, &origin, expected_sha256.as_deref()).await?;
    if let Some(p) = &inst.pack
        && p.id != staged.manifest.id
    {
        return Err(Error::InvalidPack(format!(
            "that is the pack \"{}\", but this instance has \"{}\"",
            staged.manifest.id, p.id
        )));
    }
    let mut report = apply_pack(ctx, inst, &staged.root, &staged.manifest, Some(origin)).await?;
    report.warnings.extend(staged.warnings.iter().cloned());
    Ok(report)
}

// ---------------------------------------------------------------------------------------------
// CurseForge mods added by the player
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AddModsReport {
    pub added: Vec<String>,
    pub updated: Vec<String>,
    pub skipped: Vec<String>,
    pub manual_downloads: Vec<ManualDownload>,
}

/// Add (or update) a CurseForge mod in an instance, plus its required dependencies.
pub async fn add_curseforge_mod(
    ctx: &InstallContext<'_>,
    inst: &mut Instance,
    project_id: u64,
    file_id: Option<u64>,
    include_prerelease: bool,
    with_dependencies: bool,
) -> Result<AddModsReport> {
    let cf = ctx.curseforge()?;
    let mut report = AddModsReport::default();
    let mut queue: Vec<(u64, Option<u64>, bool)> = vec![(project_id, file_id, true)];
    let mut seen = HashSet::new();

    while let Some((pid, fid, is_root)) = queue.pop() {
        if !seen.insert(pid) || seen.len() > 64 {
            continue;
        }
        let already = inst
            .mods
            .iter()
            .find(|m| matches!(m.source, ModSource::Curseforge { project_id: p, .. } if p == pid))
            .cloned();
        if let Some(existing) = &already {
            if !is_root {
                continue; // dependency already satisfied
            }
            if existing.origin == ModOrigin::Pack {
                report.skipped.push(format!("{} is already part of the pack", existing.name));
                continue;
            }
        }
        let result = add_one(ctx, cf, inst, pid, fid, include_prerelease, already.as_ref(), &mut report).await;
        match result {
            Ok(file) => {
                if with_dependencies {
                    for dep in file.dependencies.iter().filter(|d| d.relation_type == RELATION_REQUIRED) {
                        queue.push((dep.mod_id, None, false));
                    }
                }
            }
            Err(e) if is_root => return Err(e),
            Err(e) => report.skipped.push(format!("dependency {pid}: {e}")),
        }
    }
    Ok(report)
}

#[allow(clippy::too_many_arguments)]
async fn add_one(
    ctx: &InstallContext<'_>,
    cf: &CurseForge,
    inst: &mut Instance,
    pid: u64,
    fid: Option<u64>,
    include_prerelease: bool,
    already: Option<&InstalledMod>,
    report: &mut AddModsReport,
) -> Result<CfFile> {
    let cf_mod = cf.mod_info(pid).await?;
    let file = match fid {
        Some(f) => cf.file(pid, f).await?,
        None => cf
            .latest_file(pid, include_prerelease)
            .await?
            .ok_or_else(|| Error::other(format!("{} has no downloadable files", cf_mod.name)))?,
    };
    let key = curseforge_mod_key(pid);
    let hashes = Hashes { sha1: file.sha1(), sha256: None };
    let enabled = already.map(|m| m.enabled).unwrap_or(true);
    ctx.report("downloading", format!("Downloading {}", cf_mod.name), 0, 1, 0, file.file_length);

    // Download before touching the instance.
    let cache = ctx.paths.file_cache();
    let source_file = match &file.download_url {
        Some(url) => {
            let req = DownloadRequest {
                url: url.clone(),
                hashes: hashes.clone(),
                size: Some(file.file_length),
                label: cf_mod.name.clone(),
            };
            Some(download::fetch_to_cache(ctx.http, &cache, &req, &|_| {}).await?)
        }
        None => download::cached_file(&cache, &hashes),
    };

    if let Some(old) = already {
        ctx.store.remove_mod_files(&inst.id, &old.file_name)?;
    }
    inst.mods.retain(|m| m.key != key);
    let file_name = InstanceStore::unique_file_name(inst, &file.file_name, &key);
    let placed = match &source_file {
        Some(src) => Some(ctx.store.place_mod_file(&inst.id, src, &file_name, enabled)?),
        None => {
            report.manual_downloads.push(ManualDownload {
                mod_key: key.clone(),
                name: cf_mod.name.clone(),
                file_name: file_name.clone(),
                page_url: cf_mod.file_page_url(file.id),
            });
            None
        }
    };
    let meta = placed.as_deref().and_then(modfile::read_metadata).unwrap_or_default();
    inst.mods.push(InstalledMod {
        key,
        file_name,
        enabled,
        origin: ModOrigin::User,
        required: false,
        source: ModSource::Curseforge { project_id: pid, file_id: file.id },
        name: cf_mod.name.clone(),
        version: Some(file.display_name.clone()).filter(|s| !s.is_empty()),
        category: cf_mod.categories.first().map(|c| c.name.clone()),
        description: Some(cf_mod.summary.clone()).filter(|s| !s.is_empty()),
        authors: cf_mod.author_names(),
        hytale_id: meta.hytale_id(),
        icon_url: cf_mod.icon_url(),
        website: Some(cf_mod.page_url()),
        sha1: hashes.sha1.clone(),
        size: Some(file.file_length),
    });
    ctx.store.save(inst)?;
    if already.is_some() {
        report.updated.push(cf_mod.name.clone());
    } else {
        report.added.push(cf_mod.name.clone());
    }
    ctx.report("done", format!("{} added", cf_mod.name), 1, 1, file.file_length, file.file_length);
    Ok(file)
}

/// Place manually downloaded mod files (found by file name in `search_dirs`, typically the
/// Downloads folder) into the instance. Files with a known SHA-1 must match it.
pub fn import_manual_downloads(
    store: &InstanceStore,
    inst: &mut Instance,
    search_dirs: &[PathBuf],
) -> Result<Vec<String>> {
    let mut imported = Vec::new();
    for idx in 0..inst.mods.len() {
        let m = inst.mods[idx].clone();
        if store.mod_file_path(&inst.id, &m).exists() {
            continue;
        }
        for dir in search_dirs {
            let candidate = dir.join(&m.file_name);
            if !candidate.is_file() {
                continue;
            }
            if let Some(expected) = m.sha1.as_deref()
                && hash_file(&candidate)?.sha1 != expected
            {
                continue;
            }
            let placed = store.place_mod_file(&inst.id, &candidate, &m.file_name, m.enabled)?;
            if let Some(meta) = modfile::read_metadata(&placed) {
                let entry = &mut inst.mods[idx];
                entry.hytale_id = entry.hytale_id.clone().or(meta.hytale_id());
            }
            imported.push(m.name.clone());
            break;
        }
    }
    if !imported.is_empty() {
        store.save(inst)?;
    }
    Ok(imported)
}

// ---------------------------------------------------------------------------------------------
// Export: instance -> .infpack
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ExportOptions {
    pub id: String,
    pub name: String,
    pub version: String,
    pub summary: String,
    pub authors: Vec<String>,
    pub links: PackLinks,
    pub news: Option<String>,
    pub accent: Option<String>,
    pub accent_alt: Option<String>,
    /// Paths under the instance's UserData to ship as overrides, e.g. `Saves/Starter World`.
    pub include_paths: Vec<String>,
    /// Ship disabled mods as optional entries that start disabled.
    pub include_disabled: bool,
}

fn export_mod_id(m: &InstalledMod, used: &mut HashSet<String>) -> String {
    let base = m.key.strip_prefix("pack:").map(str::to_string).unwrap_or_else(|| slugify(&m.name));
    let base = if is_valid_id(&base) { base } else { format!("mod-{}", used.len() + 1) };
    if used.insert(base.clone()) {
        return base;
    }
    (2..).map(|n| format!("{base}-{n}")).find(|c| used.insert(c.clone())).expect("a free id exists")
}

/// Copy a UserData path into the pack's overrides, leaving out mod files (those belong in `mods`).
fn copy_override(src: &Path, dst: &Path, under_mods: bool) -> Result<()> {
    if src.is_file() {
        if under_mods && modfile::is_mod_candidate(src) {
            return Ok(());
        }
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent).at(parent)?;
        }
        fs::copy(src, dst).at(dst)?;
        return Ok(());
    }
    if under_mods {
        if modfile::is_mod_candidate(src) {
            return Ok(());
        }
        fs::create_dir_all(dst).at(dst)?;
        for entry in fs::read_dir(src).at(src)?.flatten() {
            copy_override(&entry.path(), &dst.join(entry.file_name()), false)?;
        }
        return Ok(());
    }
    copy_dir_all(src, dst)
}

/// Export an instance as a `.infpack`. CurseForge and URL mods are referenced, everything else
/// (local mods) is embedded.
pub fn export_pack(
    store: &InstanceStore,
    paths: &AppPaths,
    inst: &Instance,
    opts: &ExportOptions,
    out_file: &Path,
) -> Result<PackManifest> {
    let staging = paths.temp().join(format!("export-{}", uuid::Uuid::new_v4().simple()));
    let result = (|| -> Result<PackManifest> {
        fs::create_dir_all(&staging).at(&staging)?;
        let mut manifest = PackManifest::new(opts.id.trim(), opts.name.trim(), opts.version.trim());
        manifest.summary = opts.summary.trim().to_string();
        manifest.authors = opts.authors.iter().map(|a| a.trim().to_string()).filter(|a| !a.is_empty()).collect();
        manifest.links = opts.links.clone();
        manifest.news = opts.news.clone().filter(|n| !n.trim().is_empty());

        let previous = store.pack_manifest(&inst.id);
        if let Some(prev) = &previous {
            manifest.description = prev.description.clone();
            manifest.license = prev.license.clone();
            manifest.game = prev.game.clone();
            manifest.branding = prev.branding.clone();
            for rel in prev.branding.local_files() {
                let src = safe_join(&store.pack_dir(&inst.id), rel)?;
                if src.is_file() {
                    let dst = safe_join(&staging, rel)?;
                    if let Some(parent) = dst.parent() {
                        fs::create_dir_all(parent).at(parent)?;
                    }
                    fs::copy(&src, &dst).at(&dst)?;
                }
            }
        }
        if opts.accent.is_some() {
            manifest.branding.accent = opts.accent.clone();
        }
        if opts.accent_alt.is_some() {
            manifest.branding.accent_alt = opts.accent_alt.clone();
        }

        let prev_flags: HashMap<String, bool> = previous
            .as_ref()
            .map(|m| m.mods.iter().map(|pm| (pack_mod_key(&pm.id), pm.required)).collect())
            .unwrap_or_default();
        let mut used_ids = HashSet::new();
        for m in &inst.mods {
            if !m.enabled && !opts.include_disabled {
                continue;
            }
            let id = export_mod_id(m, &mut used_ids);
            // Enabled mods become required unless the original pack made them optional.
            let required = m.enabled && prev_flags.get(&m.key).copied().unwrap_or(true);
            let file_on_disk = store.mod_file_path(&inst.id, m);
            let mut hashes = Hashes { sha1: m.sha1.clone(), sha256: None };
            let source = match &m.source {
                ModSource::Curseforge { .. } => m.source.clone(),
                ModSource::Url { .. } => {
                    if hashes.sha1.is_none() && file_on_disk.is_file() {
                        hashes.sha1 = Some(hash_file(&file_on_disk)?.sha1);
                    }
                    m.source.clone()
                }
                ModSource::File { .. } | ModSource::Local => {
                    if !file_on_disk.exists() {
                        return Err(Error::other(format!("{} is missing on disk, so it can't be included", m.name)));
                    }
                    let rel = format!("mods/{}", m.file_name);
                    let dst = safe_join(&staging, &rel)?;
                    if file_on_disk.is_dir() {
                        copy_dir_all(&file_on_disk, &dst)?;
                        hashes = Hashes::default();
                    } else {
                        if let Some(parent) = dst.parent() {
                            fs::create_dir_all(parent).at(parent)?;
                        }
                        fs::copy(&file_on_disk, &dst).at(&dst)?;
                        hashes.sha1 = Some(hash_file(&dst)?.sha1);
                    }
                    ModSource::File { path: rel }
                }
            };
            manifest.mods.push(PackMod {
                id,
                name: Some(m.name.clone()),
                category: m.category.clone(),
                description: m.description.clone(),
                required,
                enabled_by_default: m.enabled,
                source,
                hashes,
                size: m.size,
            });
        }

        let user_data = store.user_data_dir(&inst.id);
        let overrides_root = staging.join(DEFAULT_OVERRIDES_DIR);
        for p in &opts.include_paths {
            let p = p.trim().trim_matches('/');
            if p.is_empty() {
                continue;
            }
            let src = safe_join(&user_data, p)?;
            if !src.exists() {
                continue;
            }
            let dst = safe_join(&overrides_root, p)?;
            let under_mods = p.split('/').next().is_some_and(|first| first.eq_ignore_ascii_case("Mods"));
            copy_override(&src, &dst, under_mods && !p.contains('/'))?;
        }

        manifest.validate()?;
        write_json_pretty(&staging.join(PACK_MANIFEST_FILE), &manifest)?;
        write_archive(&staging, out_file)?;
        Ok(manifest)
    })();
    let _ = fs::remove_dir_all(&staging);
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::progress::NoProgress;
    use std::io::Write;

    fn jar_bytes(group: &str, name: &str) -> Vec<u8> {
        let mut buf = std::io::Cursor::new(Vec::new());
        {
            let mut z = zip::ZipWriter::new(&mut buf);
            z.start_file("manifest.json", zip::write::SimpleFileOptions::default()).unwrap();
            write!(z, r#"{{"Group":"{group}","Name":"{name}","Version":"1.0.0"}}"#).unwrap();
            z.finish().unwrap();
        }
        buf.into_inner()
    }

    /// Builds a folder pack with embedded mods only (no network needed).
    fn write_pack(dir: &Path, version: &str, mods: &[(&str, bool, bool)], config: &str) {
        fs::create_dir_all(dir.join("mods")).unwrap();
        fs::create_dir_all(dir.join("overrides/Configs")).unwrap();
        let mut manifest = PackManifest::new("test-pack", "Test Pack", version);
        for (id, required, default_on) in mods {
            let file = format!("mods/{id}.jar");
            fs::write(dir.join(&file), jar_bytes("Test", id)).unwrap();
            manifest.mods.push(PackMod {
                id: id.to_string(),
                name: Some(id.to_uppercase()),
                category: None,
                description: None,
                required: *required,
                enabled_by_default: *default_on,
                source: ModSource::File { path: file },
                hashes: Hashes::default(),
                size: None,
            });
        }
        fs::write(dir.join("overrides/Configs/game.json"), config).unwrap();
        write_json_pretty(&dir.join(PACK_MANIFEST_FILE), &manifest).unwrap();
    }

    /// The launcher's default pack list resolves and the official pack installs from it.
    /// Needs the network: `cargo test -p infinite-core -- --ignored`.
    #[tokio::test]
    #[ignore = "needs network"]
    async fn official_pack_index_installs() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = AppPaths::new(tmp.path().join("data"));
        paths.ensure().unwrap();
        let store = InstanceStore::new(paths.instances());
        let http = crate::download::http_client("hytale-infinite-tests").unwrap();
        let ctx = InstallContext {
            paths: &paths,
            store: &store,
            http: &http,
            curseforge: None,
            progress: &NoProgress,
            concurrency: 2,
            task: "test".into(),
        };
        let index = fetch_index(&http, crate::settings::DEFAULT_PACK_INDEX).await.unwrap();
        let entry = index.packs.iter().find(|p| p.id == "hytale-infinite").expect("official pack is listed");
        assert!(entry.url.starts_with("https://"), "relative URL resolved: {}", entry.url);
        let (inst, _) =
            install_new_instance(&ctx, PackOrigin::Url { url: entry.url.clone() }, None, entry.sha256.clone())
                .await
                .unwrap();
        let pack = inst.pack.as_ref().unwrap();
        assert_eq!((pack.id.as_str(), pack.version.as_str()), ("hytale-infinite", entry.version.as_str()));
    }

    #[tokio::test]
    async fn install_update_preserves_choices_and_edits() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = AppPaths::new(tmp.path().join("data"));
        paths.ensure().unwrap();
        let store = InstanceStore::new(paths.instances());
        let http = reqwest::Client::new();
        let ctx = InstallContext {
            paths: &paths,
            store: &store,
            http: &http,
            curseforge: None,
            progress: &NoProgress,
            concurrency: 2,
            task: "test".into(),
        };

        let pack_dir = tmp.path().join("pack");
        write_pack(&pack_dir, "1.0.0", &[("core", true, true), ("extra", false, true), ("fancy", false, false)], "v1");
        let (mut inst, report) =
            install_new_instance(&ctx, PackOrigin::Folder { path: pack_dir.clone() }, None, None).await.unwrap();
        assert_eq!(report.added.len(), 3);
        let enabled: Vec<_> = inst.mods.iter().filter(|m| m.enabled).map(|m| m.key.as_str()).collect();
        assert!(enabled.contains(&"pack:core") && enabled.contains(&"pack:extra"));
        assert!(!inst.mods.iter().find(|m| m.key == "pack:fancy").unwrap().enabled);
        assert!(store.disabled_dir(&inst.id).join("fancy.jar").is_file());
        assert_eq!(inst.mods[0].hytale_id.as_deref(), Some("Test:core"));
        let cfg = store.user_data_dir(&inst.id).join("Configs/game.json");
        assert_eq!(fs::read_to_string(&cfg).unwrap(), "v1");

        // Player turns "extra" off and edits nothing; then the pack updates.
        store.set_mod_enabled(&mut inst, "pack:extra", false).unwrap();
        write_pack(&pack_dir, "1.1.0", &[("core", true, true), ("extra", false, true), ("newmod", false, true)], "v2");
        fs::remove_file(pack_dir.join("mods/fancy.jar")).unwrap();
        let report = update_instance(&ctx, &mut inst, None, None).await.unwrap();
        assert_eq!(report.added, vec!["NEWMOD"]);
        assert_eq!(report.removed, vec!["FANCY"]);
        assert_eq!(report.unchanged, 2);
        assert!(!inst.mods.iter().find(|m| m.key == "pack:extra").unwrap().enabled, "choice kept");
        assert_eq!(fs::read_to_string(&cfg).unwrap(), "v2", "untouched config refreshed");
        assert_eq!(inst.pack.as_ref().unwrap().version, "1.1.0");

        // Player edits the config; the next update must keep the edit.
        fs::write(&cfg, "player edit").unwrap();
        write_pack(&pack_dir, "1.2.0", &[("core", true, true), ("extra", false, true), ("newmod", false, true)], "v3");
        let report = update_instance(&ctx, &mut inst, None, None).await.unwrap();
        assert_eq!(report.kept_user_files, vec!["Configs/game.json"]);
        assert_eq!(fs::read_to_string(&cfg).unwrap(), "player edit");

        // Export round trip.
        let out = tmp.path().join("export.infpack");
        let opts = ExportOptions {
            id: "my-export".into(),
            name: "My Export".into(),
            version: "0.1.0".into(),
            include_paths: vec!["Configs".into()],
            include_disabled: true,
            ..Default::default()
        };
        let exported = export_pack(&store, &paths, &inst, &opts, &out).unwrap();
        assert_eq!(exported.mods.len(), 3);
        let extra = exported.mods.iter().find(|m| m.id == "extra").unwrap();
        assert!(!extra.required && !extra.enabled_by_default);
        let (again, _) = install_new_instance(&ctx, PackOrigin::Archive { path: out }, None, None).await.unwrap();
        assert_eq!(again.mods.len(), 3);
        assert_eq!(
            fs::read_to_string(store.user_data_dir(&again.id).join("Configs/game.json")).unwrap(),
            "player edit"
        );
    }
}
