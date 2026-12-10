//! Tauri commands: the frontend's API. Thin wrappers over `infinite_core`.

use std::fs;
use std::path::PathBuf;

use infinite_core::Error;
use infinite_core::curseforge::{CfCategory, CfFile, CurseForge, SearchPage, SearchParams};
use infinite_core::hytale::HytaleEnvironment;
use infinite_core::instance::{InstalledMod, Instance, InstanceSummary, ModView, PackOrigin};
use infinite_core::launch::{self, LaunchPhase, OpenMode, RestoreOutcome, VANILLA_TARGET};
use infinite_core::modfile;
use infinite_core::news::{self, NewsItem};
use infinite_core::official_launcher;
use infinite_core::pack::{self, PACK_FILE_EXTENSION, PackIndexEntry, is_newer_version};
use infinite_core::pack_install::{self, AddModsReport, ExportOptions, InstallContext, InstallReport};
use infinite_core::progress::{Progress, ProgressUpdate};
use infinite_core::settings::{BUILD_CURSEFORGE_API_KEY, Settings};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

use crate::state::{ActiveSession, AppState, Assist, CmdError, CmdResult, EventProgress};

fn err(code: &str, message: impl Into<String>) -> CmdError {
    CmdError { code: code.to_string(), message: message.into() }
}

/// Mods can't be changed while that instance is being played (files are in use).
pub fn ensure_not_playing(state: &AppState, id: &str) -> CmdResult<()> {
    if state.active_session().is_some_and(|a| a.session.target == id) {
        return Err(err("playing", "Close Hytale before changing this instance."));
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// Dialog helpers (blocking dialogs must not run on the async runtime's worker)
// ---------------------------------------------------------------------------------------------

fn dialog_path(p: tauri_plugin_dialog::FilePath) -> CmdResult<PathBuf> {
    p.into_path().map_err(|e| err("io", e.to_string()))
}

async fn pick_files(app: &AppHandle, title: &str, filter: (&str, &[&str]), multiple: bool) -> CmdResult<Vec<PathBuf>> {
    let app = app.clone();
    let title = title.to_string();
    let (name, exts) = (filter.0.to_string(), filter.1.iter().map(|s| s.to_string()).collect::<Vec<_>>());
    let picked = tokio::task::spawn_blocking(move || {
        let exts: Vec<&str> = exts.iter().map(String::as_str).collect();
        let dialog = app.dialog().file().set_title(&title).add_filter(&name, &exts);
        if multiple {
            dialog.blocking_pick_files().unwrap_or_default()
        } else {
            dialog.blocking_pick_file().into_iter().collect()
        }
    })
    .await?;
    picked.into_iter().map(dialog_path).collect()
}

async fn pick_folder(app: &AppHandle, title: &str) -> CmdResult<Option<PathBuf>> {
    let app = app.clone();
    let title = title.to_string();
    let picked =
        tokio::task::spawn_blocking(move || app.dialog().file().set_title(&title).blocking_pick_folder()).await?;
    picked.map(dialog_path).transpose()
}

async fn pick_save(app: &AppHandle, title: &str, file_name: &str) -> CmdResult<Option<PathBuf>> {
    let app = app.clone();
    let (title, file_name) = (title.to_string(), file_name.to_string());
    let picked = tokio::task::spawn_blocking(move || {
        app.dialog()
            .file()
            .set_title(&title)
            .set_file_name(&file_name)
            .add_filter("Infinite pack", &[PACK_FILE_EXTENSION])
            .blocking_save_file()
    })
    .await?;
    picked.map(dialog_path).transpose()
}

/// A `.infpack` file among command-line arguments (file association / "Open with").
pub fn pack_file_from_args(args: &[String]) -> Option<PathBuf> {
    args.iter()
        .skip(1)
        .map(PathBuf::from)
        .find(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case(PACK_FILE_EXTENSION)) && p.is_file())
}

// ---------------------------------------------------------------------------------------------
// App & environment
// ---------------------------------------------------------------------------------------------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    version: &'static str,
    data_dir: PathBuf,
    instances_dir: PathBuf,
    build_has_curseforge_key: bool,
    platform: &'static str,
}

#[tauri::command]
pub async fn app_info(state: State<'_, AppState>) -> CmdResult<AppInfo> {
    Ok(AppInfo {
        version: env!("CARGO_PKG_VERSION"),
        data_dir: state.paths.root().to_path_buf(),
        instances_dir: state.paths.instances(),
        build_has_curseforge_key: BUILD_CURSEFORGE_API_KEY.is_some(),
        platform: std::env::consts::OS,
    })
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionView {
    pub target: String,
    pub phase: LaunchPhase,
    pub started_at: u64,
    /// Whether an instance's folders stand in for the player's own.
    pub switched_user_data: bool,
    /// What Hytale: Infinite is doing with the official launcher.
    pub assist: Assist,
}

impl From<&ActiveSession> for SessionView {
    fn from(a: &ActiveSession) -> Self {
        Self {
            target: a.session.target.clone(),
            phase: a.phase,
            started_at: a.session.started_at,
            switched_user_data: a.session.linked_into.is_some(),
            assist: a.assist,
        }
    }
}

/// Payload of the `launch-state` event.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LaunchStateEvent {
    pub session: Option<SessionView>,
    pub restored: Option<RestoreOutcome>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvironmentView {
    #[serde(flatten)]
    env: HytaleEnvironment,
    vanilla_user_data_dir: PathBuf,
    session: Option<SessionView>,
}

#[tauri::command]
pub async fn get_environment(state: State<'_, AppState>) -> CmdResult<EnvironmentView> {
    let env = state.environment();
    let active = state.active_session();
    let vanilla = launch::game_user_data_dir(&env, &state.paths);
    Ok(EnvironmentView { env, vanilla_user_data_dir: vanilla, session: active.as_ref().map(SessionView::from) })
}

#[tauri::command]
pub async fn take_pending_open(state: State<'_, AppState>) -> CmdResult<Option<String>> {
    Ok(state.pending_open.lock().expect("pending lock").take().map(|p| p.to_string_lossy().into_owned()))
}

// ---------------------------------------------------------------------------------------------
// Settings
// ---------------------------------------------------------------------------------------------

#[tauri::command]
pub async fn get_settings(state: State<'_, AppState>) -> CmdResult<Settings> {
    Ok(state.settings())
}

#[tauri::command]
pub async fn save_settings(state: State<'_, AppState>, settings: Settings) -> CmdResult<Settings> {
    let settings = settings.normalized();
    settings.save(&state.paths)?;
    *state.settings.write().expect("settings lock") = settings.clone();
    Ok(settings)
}

#[tauri::command]
pub async fn select_target(state: State<'_, AppState>, target: String) -> CmdResult<()> {
    let mut settings = state.settings();
    if settings.last_target.as_deref() == Some(target.as_str()) {
        return Ok(());
    }
    settings.last_target = Some(target);
    settings.save(&state.paths)?;
    *state.settings.write().expect("settings lock") = settings;
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// Instances & mods
// ---------------------------------------------------------------------------------------------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstancePaths {
    root: PathBuf,
    user_data: PathBuf,
    mods: PathBuf,
    disabled_mods: PathBuf,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstanceDetail {
    #[serde(flatten)]
    summary: InstanceSummary,
    mods: Vec<ModView>,
    paths: InstancePaths,
    busy: bool,
    playing: bool,
}

fn detail(state: &AppState, inst: &Instance) -> InstanceDetail {
    InstanceDetail {
        summary: state.store.summary(inst),
        mods: state.store.mod_views(inst),
        paths: InstancePaths {
            root: state.store.dir(&inst.id),
            user_data: state.store.user_data_dir(&inst.id),
            mods: state.store.mods_dir(&inst.id),
            disabled_mods: state.store.disabled_dir(&inst.id),
        },
        busy: state.is_busy(&inst.id),
        playing: state.active_session().is_some_and(|a| a.session.target == inst.id),
    }
}

#[tauri::command]
pub async fn list_instances(state: State<'_, AppState>) -> CmdResult<Vec<InstanceSummary>> {
    Ok(state.store.list()?.iter().map(|i| state.store.summary(i)).collect())
}

#[tauri::command]
pub async fn get_instance(state: State<'_, AppState>, id: String) -> CmdResult<InstanceDetail> {
    let mut inst = state.store.load(&id)?;
    if !state.is_busy(&id) && state.store.reconcile(&mut inst)? {
        state.store.save(&inst)?;
    }
    Ok(detail(&state, &inst))
}

#[tauri::command]
pub async fn create_instance(app: AppHandle, state: State<'_, AppState>, name: String) -> CmdResult<InstanceSummary> {
    let inst = state.store.create(&name)?;
    let _ = app.emit("instances-changed", ());
    Ok(state.store.summary(&inst))
}

#[tauri::command]
pub async fn rename_instance(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    name: String,
) -> CmdResult<InstanceSummary> {
    let name = name.trim();
    if name.is_empty() {
        return Err(err("invalid", "The name can't be empty."));
    }
    let _guard = state.begin_op(&id)?;
    let mut inst = state.store.load(&id)?;
    inst.name = name.to_string();
    state.store.save(&inst)?;
    let _ = app.emit("instances-changed", ());
    Ok(state.store.summary(&inst))
}

#[tauri::command]
pub async fn delete_instance(app: AppHandle, state: State<'_, AppState>, id: String) -> CmdResult<()> {
    ensure_not_playing(&state, &id)?;
    let _guard = state.begin_op(&id)?;
    state.store.delete(&id)?;
    let _ = app.emit("instances-changed", ());
    Ok(())
}

#[tauri::command]
pub async fn set_mod_enabled(state: State<'_, AppState>, id: String, key: String, enabled: bool) -> CmdResult<()> {
    ensure_not_playing(&state, &id)?;
    let _guard = state.begin_op(&id)?;
    let mut inst = state.store.load(&id)?;
    state.store.set_mod_enabled(&mut inst, &key, enabled)?;
    Ok(())
}

/// Turn several mods on or off at once (required mods are skipped when turning off).
#[tauri::command]
pub async fn set_mods_enabled(
    state: State<'_, AppState>,
    id: String,
    keys: Vec<String>,
    enabled: bool,
) -> CmdResult<()> {
    ensure_not_playing(&state, &id)?;
    let _guard = state.begin_op(&id)?;
    let mut inst = state.store.load(&id)?;
    for key in &keys {
        if !enabled && inst.mods.iter().any(|m| &m.key == key && m.required) {
            continue;
        }
        state.store.set_mod_enabled(&mut inst, key, enabled)?;
    }
    Ok(())
}

#[tauri::command]
pub async fn remove_mod(state: State<'_, AppState>, id: String, key: String) -> CmdResult<()> {
    ensure_not_playing(&state, &id)?;
    let _guard = state.begin_op(&id)?;
    let mut inst = state.store.load(&id)?;
    state.store.remove_mod(&mut inst, &key)?;
    Ok(())
}

/// Add mods from disk. With `paths` empty, a file picker is shown.
#[tauri::command]
pub async fn add_local_mods(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    paths: Option<Vec<PathBuf>>,
) -> CmdResult<Vec<InstalledMod>> {
    ensure_not_playing(&state, &id)?;
    let files = match paths.filter(|p| !p.is_empty()) {
        Some(p) => p,
        None => pick_files(&app, "Add mods", ("Hytale mods", &["jar", "zip"]), true).await?,
    };
    if files.is_empty() {
        return Ok(Vec::new());
    }
    let _guard = state.begin_op(&id)?;
    let mut inst = state.store.load(&id)?;
    let mut added = Vec::new();
    for f in files {
        if !modfile::is_mod_candidate(&f) {
            continue;
        }
        added.push(state.store.add_local_mod(&mut inst, &f)?);
    }
    Ok(added)
}

#[tauri::command]
pub async fn import_manual_downloads(state: State<'_, AppState>, id: String) -> CmdResult<Vec<String>> {
    ensure_not_playing(&state, &id)?;
    let dirs: Vec<PathBuf> = [dirs::download_dir(), dirs::desktop_dir()].into_iter().flatten().collect();
    let _guard = state.begin_op(&id)?;
    let mut inst = state.store.load(&id)?;
    Ok(pack_install::import_manual_downloads(&state.store, &mut inst, &dirs)?)
}

#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum OpenTarget {
    Instance { id: String },
    UserData { id: String },
    Mods { id: String },
    HytaleData,
    LauncherData,
    VanillaUserData,
}

#[tauri::command]
pub async fn open_path(app: AppHandle, state: State<'_, AppState>, target: OpenTarget) -> CmdResult<()> {
    let path = match target {
        OpenTarget::Instance { id } => {
            state.store.load(&id)?;
            state.store.dir(&id)
        }
        OpenTarget::UserData { id } => {
            state.store.load(&id)?;
            state.store.user_data_dir(&id)
        }
        OpenTarget::Mods { id } => {
            state.store.load(&id)?;
            state.store.mods_dir(&id)
        }
        OpenTarget::HytaleData => state.environment().data_dir,
        OpenTarget::LauncherData => state.paths.root().to_path_buf(),
        OpenTarget::VanillaUserData => launch::game_user_data_dir(&state.environment(), &state.paths),
    };
    if !path.exists() {
        fs::create_dir_all(&path).map_err(|e| err("io", format!("{}: {e}", path.display())))?;
    }
    app.opener().open_path(path.to_string_lossy(), None::<&str>).map_err(|e| err("open", e.to_string()))
}

#[tauri::command]
pub async fn open_url(app: AppHandle, url: String) -> CmdResult<()> {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err(err("invalid", "Only web links can be opened."));
    }
    app.opener().open_url(url, None::<&str>).map_err(|e| err("open", e.to_string()))
}

// ---------------------------------------------------------------------------------------------
// CurseForge
// ---------------------------------------------------------------------------------------------

fn cf(state: &AppState) -> CmdResult<CurseForge> {
    state.curseforge().ok_or_else(|| Error::CurseForgeKeyMissing.into())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CfStatus {
    configured: bool,
    source: &'static str,
}

#[tauri::command]
pub async fn cf_status(state: State<'_, AppState>) -> CmdResult<CfStatus> {
    let s = state.settings();
    let source = if s.curseforge_api_key.is_some() {
        "settings"
    } else if BUILD_CURSEFORGE_API_KEY.is_some() {
        "build"
    } else {
        "none"
    };
    Ok(CfStatus { configured: source != "none", source })
}

#[tauri::command]
pub async fn cf_search(state: State<'_, AppState>, params: SearchParams) -> CmdResult<SearchPage> {
    Ok(cf(&state)?.search(&params).await?)
}

#[tauri::command]
pub async fn cf_categories(state: State<'_, AppState>) -> CmdResult<Vec<CfCategory>> {
    Ok(cf(&state)?.categories().await?)
}

#[tauri::command]
pub async fn cf_mod_files(state: State<'_, AppState>, mod_id: u64) -> CmdResult<Vec<CfFile>> {
    Ok(cf(&state)?.mod_files(mod_id, 0, 50).await?)
}

#[tauri::command]
pub async fn cf_install(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    project_id: u64,
    file_id: Option<u64>,
) -> CmdResult<AddModsReport> {
    ensure_not_playing(&state, &id)?;
    let cf = cf(&state)?;
    let _guard = state.begin_op(&id)?;
    let settings = state.settings();
    let progress = EventProgress::new(app.clone());
    let ctx = InstallContext {
        paths: &state.paths,
        store: &state.store,
        http: &state.http,
        curseforge: Some(&cf),
        progress: &progress,
        concurrency: settings.max_concurrent_downloads as usize,
        task: format!("mod:{id}"),
    };
    let mut inst = state.store.load(&id)?;
    let result =
        pack_install::add_curseforge_mod(&ctx, &mut inst, project_id, file_id, settings.include_prerelease_files, true)
            .await;
    report_failure(&progress, &ctx.task, &result);
    Ok(result?)
}

fn report_failure<T>(progress: &EventProgress, task: &str, result: &infinite_core::Result<T>) {
    if let Err(e) = result {
        progress.report(ProgressUpdate {
            task: task.to_string(),
            stage: "failed".into(),
            message: e.to_string(),
            ..Default::default()
        });
    }
}

// ---------------------------------------------------------------------------------------------
// Packs
// ---------------------------------------------------------------------------------------------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IndexResult {
    url: String,
    name: String,
    packs: Vec<PackIndexEntry>,
    error: Option<String>,
}

#[tauri::command]
pub async fn list_pack_index(state: State<'_, AppState>) -> CmdResult<Vec<IndexResult>> {
    let mut out = Vec::new();
    for url in state.settings().pack_indexes {
        out.push(match pack_install::fetch_index(&state.http, &url).await {
            Ok(index) => IndexResult { url, name: index.name, packs: index.packs, error: None },
            Err(e) => IndexResult { url, name: String::new(), packs: Vec::new(), error: Some(e.to_string()) },
        });
    }
    Ok(out)
}

#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum PackSourceArg {
    Url {
        url: String,
    },
    /// `path` omitted: show a file picker.
    Archive {
        path: Option<PathBuf>,
    },
    /// `path` omitted: show a folder picker.
    Folder {
        path: Option<PathBuf>,
    },
}

async fn resolve_source(app: &AppHandle, source: PackSourceArg) -> CmdResult<Option<PackOrigin>> {
    Ok(match source {
        PackSourceArg::Url { url } => Some(PackOrigin::Url { url: url.trim().to_string() }),
        PackSourceArg::Archive { path: Some(path) } => Some(PackOrigin::Archive { path }),
        PackSourceArg::Archive { path: None } => {
            pick_files(app, "Install a pack", ("Infinite pack", &[PACK_FILE_EXTENSION, "zip"]), false)
                .await?
                .into_iter()
                .next()
                .map(|path| PackOrigin::Archive { path })
        }
        PackSourceArg::Folder { path: Some(path) } => Some(PackOrigin::Folder { path }),
        PackSourceArg::Folder { path: None } => pick_folder(app, "Choose a pack folder (containing pack.json)")
            .await?
            .map(|path| PackOrigin::Folder { path }),
    })
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallPackRequest {
    source: PackSourceArg,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    sha256: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallOutcome {
    instance: InstanceSummary,
    report: InstallReport,
}

#[tauri::command]
pub async fn install_pack(
    app: AppHandle,
    state: State<'_, AppState>,
    request: InstallPackRequest,
) -> CmdResult<Option<InstallOutcome>> {
    let Some(origin) = resolve_source(&app, request.source).await? else {
        return Ok(None);
    };
    let _guard = state.begin_op("__install__")?;
    let cf = state.curseforge();
    let settings = state.settings();
    let progress = EventProgress::new(app.clone());
    let ctx = InstallContext {
        paths: &state.paths,
        store: &state.store,
        http: &state.http,
        curseforge: cf.as_ref(),
        progress: &progress,
        concurrency: settings.max_concurrent_downloads as usize,
        task: "install".into(),
    };
    let result = pack_install::install_new_instance(&ctx, origin, request.name, request.sha256).await;
    report_failure(&progress, &ctx.task, &result);
    let (inst, report) = result?;
    let _ = app.emit("instances-changed", ());
    Ok(Some(InstallOutcome { instance: state.store.summary(&inst), report }))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdatePackRequest {
    id: String,
    #[serde(default)]
    source: Option<PackSourceArg>,
    #[serde(default)]
    sha256: Option<String>,
}

#[tauri::command]
pub async fn update_pack(
    app: AppHandle,
    state: State<'_, AppState>,
    request: UpdatePackRequest,
) -> CmdResult<Option<InstallReport>> {
    ensure_not_playing(&state, &request.id)?;
    let origin = match request.source {
        Some(src) => match resolve_source(&app, src).await? {
            Some(o) => Some(o),
            None => return Ok(None),
        },
        None => None,
    };
    Ok(Some(update_instance(&app, &state, &request.id, origin, request.sha256).await?))
}

/// Update an instance's pack, from `origin` or where it came from.
pub async fn update_instance(
    app: &AppHandle,
    state: &AppState,
    id: &str,
    origin: Option<PackOrigin>,
    sha256: Option<String>,
) -> CmdResult<InstallReport> {
    let _guard = state.begin_op(id)?;
    let cf = state.curseforge();
    let settings = state.settings();
    let progress = EventProgress::new(app.clone());
    let ctx = InstallContext {
        paths: &state.paths,
        store: &state.store,
        http: &state.http,
        curseforge: cf.as_ref(),
        progress: &progress,
        concurrency: settings.max_concurrent_downloads as usize,
        task: format!("update:{id}"),
    };
    let mut inst = state.store.load(id)?;
    let result = pack_install::update_instance(&ctx, &mut inst, origin, sha256).await;
    report_failure(&progress, &ctx.task, &result);
    let report = result?;
    let _ = app.emit("instances-changed", ());
    Ok(report)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PackUpdate {
    pub instance_id: String,
    pub pack_id: String,
    pub installed: String,
    pub latest: String,
    pub url: String,
    pub sha256: Option<String>,
}

/// Compare installed packs against the configured pack indexes.
#[tauri::command]
pub async fn check_pack_updates(state: State<'_, AppState>) -> CmdResult<Vec<PackUpdate>> {
    find_pack_updates(&state).await
}

pub async fn find_pack_updates(state: &AppState) -> CmdResult<Vec<PackUpdate>> {
    let mut entries: Vec<PackIndexEntry> = Vec::new();
    for url in state.settings().pack_indexes {
        if let Ok(index) = pack_install::fetch_index(&state.http, &url).await {
            entries.extend(index.packs);
        }
    }
    let mut updates = Vec::new();
    for inst in state.store.list()? {
        let Some(pack) = &inst.pack else { continue };
        if matches!(pack.origin, Some(PackOrigin::Folder { .. })) {
            continue; // development packs are re-synced by hand
        }
        if let Some(entry) =
            entries.iter().filter(|e| e.id == pack.id && is_newer_version(&e.version, &pack.version)).max_by(|a, b| {
                if is_newer_version(&a.version, &b.version) {
                    std::cmp::Ordering::Greater
                } else {
                    std::cmp::Ordering::Less
                }
            })
        {
            updates.push(PackUpdate {
                instance_id: inst.id.clone(),
                pack_id: pack.id.clone(),
                installed: pack.version.clone(),
                latest: entry.version.clone(),
                url: entry.url.clone(),
                sha256: entry.sha256.clone(),
            });
        }
    }
    Ok(updates)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UserDataEntry {
    path: String,
    is_dir: bool,
    size: u64,
}

/// Candidate paths for a pack's overrides: worlds, mod config folders, other top-level files.
#[tauri::command]
pub async fn list_user_data_entries(state: State<'_, AppState>, id: String) -> CmdResult<Vec<UserDataEntry>> {
    let root = state.store.user_data_dir(&id);
    state.store.load(&id)?;
    let mut out = Vec::new();
    let skip = ["logs", "cache", "crashreports", "screenshots"];
    let Ok(rd) = fs::read_dir(&root) else { return Ok(out) };
    let mut top: Vec<_> = rd.flatten().collect();
    top.sort_by_key(|e| e.file_name());
    for entry in top {
        let name = entry.file_name().to_string_lossy().into_owned();
        if skip.contains(&name.to_lowercase().as_str()) || name.starts_with('.') {
            continue;
        }
        let path = entry.path();
        let lower = name.to_lowercase();
        if path.is_dir() && (lower == "saves" || lower == "mods") {
            let mut children: Vec<_> = fs::read_dir(&path).map(|r| r.flatten().collect()).unwrap_or_default();
            children.sort_by_key(|e| e.file_name());
            for child in children {
                let cp = child.path();
                if lower == "mods" && (!cp.is_dir() || modfile::is_mod_candidate(&cp)) {
                    continue; // mod files themselves belong in the pack's mod list
                }
                out.push(UserDataEntry {
                    path: format!("{name}/{}", child.file_name().to_string_lossy()),
                    is_dir: cp.is_dir(),
                    size: infinite_core::fsutil::path_size(&cp),
                });
            }
            continue;
        }
        out.push(UserDataEntry { path: name, is_dir: path.is_dir(), size: infinite_core::fsutil::path_size(&path) });
    }
    Ok(out)
}

#[tauri::command]
pub async fn export_pack(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    options: ExportOptions,
) -> CmdResult<Option<String>> {
    let default_name = format!("{}-{}.{PACK_FILE_EXTENSION}", options.id.trim(), options.version.trim());
    let Some(out) = pick_save(&app, "Export pack", &default_name).await? else {
        return Ok(None);
    };
    let _guard = state.begin_op(&id)?;
    let inst = state.store.load(&id)?;
    let (store, paths) = (state.store.clone(), state.paths.clone());
    let out_clone = out.clone();
    tokio::task::spawn_blocking(move || pack_install::export_pack(&store, &paths, &inst, &options, &out_clone))
        .await??;
    Ok(Some(out.to_string_lossy().into_owned()))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BuiltArchive {
    path: String,
    warnings: Vec<String>,
}

/// Pack authors: build a `.infpack` from a pack folder.
#[tauri::command]
pub async fn build_pack_archive(app: AppHandle) -> CmdResult<Option<BuiltArchive>> {
    let Some(dir) = pick_folder(&app, "Choose the pack folder (containing pack.json)").await? else {
        return Ok(None);
    };
    let (manifest, warnings) = pack::load_manifest(&dir)?;
    let default_name = format!("{}-{}.{PACK_FILE_EXTENSION}", manifest.id, manifest.version);
    let Some(out) = pick_save(&app, "Save pack archive", &default_name).await? else {
        return Ok(None);
    };
    let out_clone = out.clone();
    tokio::task::spawn_blocking(move || pack::write_archive(&dir, &out_clone)).await??;
    Ok(Some(BuiltArchive { path: out.to_string_lossy().into_owned(), warnings }))
}

// ---------------------------------------------------------------------------------------------
// News
// ---------------------------------------------------------------------------------------------

#[tauri::command]
pub async fn get_news(state: State<'_, AppState>, url: String) -> CmdResult<Vec<NewsItem>> {
    if !url.starts_with("https://") {
        return Err(err("invalid", "News feeds must use https://"));
    }
    Ok(news::fetch_news(&state.http, &url).await?)
}

// ---------------------------------------------------------------------------------------------
// Launching
// ---------------------------------------------------------------------------------------------

/// Play the unmodded game or an instance. `force`: even if some of its mods are missing.
/// `up_to_date`: the official launcher has updated Hytale already, so the installed version is the
/// one that will run.
#[tauri::command]
pub async fn launch(
    app: AppHandle,
    state: State<'_, AppState>,
    target: String,
    force: Option<bool>,
    up_to_date: Option<bool>,
) -> CmdResult<SessionView> {
    if state.active_session().is_some() {
        return Err(err("sessionActive", "Hytale is already being launched from Hytale: Infinite."));
    }
    let _launching = state.begin_op("launch")?;
    let up_to_date = up_to_date.unwrap_or(false);
    if target != VANILLA_TARGET {
        crate::mod_fit::get_newer(&app, &state, &target, up_to_date).await;
    }
    let env = state.environment();
    if !env.data_dir_exists || env.game.is_none() {
        // Install happens in the official launcher; just open it.
        if let Some(path) = env.launcher_path.as_ref().filter(|p| p.exists()) {
            app.opener().open_path(path.to_string_lossy(), None::<&str>).map_err(|e| err("open", e.to_string()))?;
            return Err(err(
                "gameNotInstalled",
                "Hytale isn't installed yet. The official Hytale Launcher is opening: install the game there, then come back.",
            ));
        }
        return Err(Error::OfficialLauncherNotFound.into());
    }
    let settings = state.settings();
    let instance_user_data = if target == VANILLA_TARGET {
        None
    } else {
        if state.is_busy(&target) {
            return Err(Error::Busy(target).into());
        }
        let inst = state.store.load(&target)?;
        let missing: Vec<String> = state
            .store
            .mod_views(&inst)
            .into_iter()
            .filter(|m| m.info.enabled && !m.present)
            .map(|m| m.info.name)
            .collect();
        if !missing.is_empty() && !force.unwrap_or(false) {
            return Err(err(
                "missingMods",
                format!("{} enabled mod(s) are missing: {}", missing.len(), missing.join(", ")),
            ));
        }
        let version = env.game.as_ref().and_then(|g| g.version.as_deref());
        if let Some(version) = version {
            crate::mod_fit::ensure_settled(&state, &inst, crate::mod_fit::about_to_run(version, up_to_date))?;
        }
        // The instance's mods run in every world it has, without ticking them in Hytale.
        crate::world_mods::apply_now(&state, &inst, version);
        Some(state.store.user_data_dir(&target))
    };

    // Where it can, Infinite drives the official launcher itself, out of sight. One that is already
    // open is driven as it is.
    let (mode, assist) = if official_launcher::SUPPORTED {
        (OpenMode::Hidden, Assist::Starting)
    } else {
        (OpenMode::Visible, Assist::Off)
    };
    let session = launch::start(&state.paths, &env, &target, instance_user_data.as_deref(), mode)?;
    let active = ActiveSession { session, phase: LaunchPhase::WaitingForPlay, assist };
    let view = SessionView::from(&active);
    *state.session.lock().expect("session lock") = Some(active);
    #[cfg(windows)]
    crate::autoplay::spawn(
        app.clone(),
        view.started_at,
        env.launcher_path.clone().filter(|_| env.processes.launcher_running),
    );
    // Only the official pack wears our branding in the game; game_window decides.
    #[cfg(windows)]
    crate::game_window::spawn(app.clone(), view.started_at);
    if target != VANILLA_TARGET {
        crate::world_mods::spawn(app.clone(), view.started_at, target.clone());
    }

    let mut s = state.settings();
    if s.last_target.as_deref() != Some(target.as_str()) {
        s.last_target = Some(target);
        let _ = s.save(&state.paths);
        *state.settings.write().expect("settings lock") = s;
    }
    if settings.after_launch == infinite_core::settings::AfterLaunch::Minimize
        && let Some(w) = app.get_webview_window("main")
    {
        let _ = w.minimize();
    }
    let _ = app.emit("launch-state", LaunchStateEvent { session: Some(view.clone()), restored: None });
    Ok(view)
}

/// Bring the official launcher on screen (or open it), for when the player wants to see it.
/// During a session this also stops Hytale: Infinite from pressing its buttons.
#[tauri::command]
pub async fn show_official_launcher(app: AppHandle, state: State<'_, AppState>) -> CmdResult<()> {
    #[cfg(windows)]
    {
        use infinite_core::official_launcher::LauncherWindow;
        let shown = tokio::task::spawn_blocking(|| LauncherWindow::find().map(|w| w.bring_out(None))).await?;
        if shown.is_some() {
            if let Some(a) = state.active_session() {
                crate::autoplay::set_assist(&app, a.session.started_at, Assist::NeedsYou);
            }
            return Ok(());
        }
    }
    let path = state.environment().launcher_path.filter(|p| p.exists()).ok_or(Error::OfficialLauncherNotFound)?;
    app.opener().open_path(path.to_string_lossy(), None::<&str>).map_err(|e| err("open", e.to_string()))?;
    Ok(())
}
