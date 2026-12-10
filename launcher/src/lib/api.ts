// Typed access to the Rust commands and events. In a plain browser (`pnpm dev` without Tauri)
// a mock backend is used so the UI can be designed and previewed anywhere.

import { convertFileSrc, invoke, isTauri } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { mock } from "./mock";
import type * as T from "./types";

export const inTauri = isTauri();

export function toCmdError(e: unknown): T.CmdError {
  if (e && typeof e === "object" && "message" in e) {
    const o = e as { code?: string; message: unknown };
    return { code: o.code ?? "error", message: String(o.message) };
  }
  return { code: "error", message: String(e) };
}

async function call<R>(cmd: string, args?: Record<string, unknown>): Promise<R> {
  try {
    if (!inTauri) return (await mock.invoke(cmd, args)) as R;
    return await invoke<R>(cmd, args);
  } catch (e) {
    throw toCmdError(e);
  }
}

export const api = {
  appInfo: () => call<T.AppInfo>("app_info"),
  environment: () => call<T.EnvironmentView>("get_environment"),
  takePendingOpen: () => call<string | null>("take_pending_open"),
  getSettings: () => call<T.Settings>("get_settings"),
  saveSettings: (settings: T.Settings) => call<T.Settings>("save_settings", { settings }),
  selectTarget: (target: string) => call<void>("select_target", { target }),

  listInstances: () => call<T.InstanceSummary[]>("list_instances"),
  getInstance: (id: string) => call<T.InstanceDetail>("get_instance", { id }),
  createInstance: (name: string) => call<T.InstanceSummary>("create_instance", { name }),
  renameInstance: (id: string, name: string) => call<T.InstanceSummary>("rename_instance", { id, name }),
  deleteInstance: (id: string) => call<void>("delete_instance", { id }),
  setModEnabled: (id: string, key: string, enabled: boolean) => call<void>("set_mod_enabled", { id, key, enabled }),
  setModsEnabled: (id: string, keys: string[], enabled: boolean) => call<void>("set_mods_enabled", { id, keys, enabled }),
  removeMod: (id: string, key: string) => call<void>("remove_mod", { id, key }),
  addLocalMods: (id: string, paths?: string[]) =>
    call<T.InstalledMod[]>("add_local_mods", { id, paths: paths ?? null }),
  importManualDownloads: (id: string) => call<string[]>("import_manual_downloads", { id }),
  openPath: (target: T.OpenTarget) => call<void>("open_path", { target }),
  openUrl: (url: string) => call<void>("open_url", { url }),

  cfStatus: () => call<T.CfStatus>("cf_status"),
  cfSearch: (params: T.SearchParams) => call<T.SearchPage>("cf_search", { params }),
  cfCategories: () => call<T.CfCategory[]>("cf_categories"),
  cfModFiles: (modId: number) => call<T.CfFile[]>("cf_mod_files", { modId }),
  cfInstall: (id: string, projectId: number, fileId?: number | null) =>
    call<T.AddModsReport>("cf_install", { id, projectId, fileId: fileId ?? null }),

  listPackIndex: () => call<T.IndexResult[]>("list_pack_index"),
  installPack: (source: T.PackSourceArg, name?: string | null, sha256?: string | null) =>
    call<T.InstallOutcome | null>("install_pack", { request: { source, name: name ?? null, sha256: sha256 ?? null } }),
  updatePack: (id: string, source?: T.PackSourceArg | null, sha256?: string | null) =>
    call<T.InstallReport | null>("update_pack", { request: { id, source: source ?? null, sha256: sha256 ?? null } }),
  checkPackUpdates: () => call<T.PackUpdate[]>("check_pack_updates"),
  listUserDataEntries: (id: string) => call<T.UserDataEntry[]>("list_user_data_entries", { id }),
  exportPack: (id: string, options: T.ExportOptions) => call<string | null>("export_pack", { id, options }),
  buildPackArchive: () => call<T.BuiltArchive | null>("build_pack_archive"),

  getNews: (url: string) => call<T.NewsItem[]>("get_news", { url }),
  getModFit: (id: string) => call<T.ModFit>("get_mod_fit", { id }),
  playMisfits: (id: string, play: T.PlayMisfits) => call<T.ModFit>("play_misfits", { id, play }),
  launch: (target: string, options: T.LaunchOptions = {}) =>
    call<T.SessionView>("launch", { target, force: options.force ?? null, upToDate: options.upToDate ?? null }),
  showOfficialLauncher: () => call<null>("show_official_launcher"),
};

/** Subscribe to a backend event. Returns an unsubscribe function. */
export function on<P>(event: string, handler: (payload: P) => void): () => void {
  if (!inTauri) return mock.on(event, handler as (p: unknown) => void);
  let unlisten: UnlistenFn | null = null;
  let cancelled = false;
  listen<P>(event, (e) => handler(e.payload)).then((u) => {
    if (cancelled) u();
    else unlisten = u;
  });
  return () => {
    cancelled = true;
    unlisten?.();
  };
}

/** Files dropped onto the window (paths), for adding mods by drag and drop. */
export function onFileDrop(handler: (paths: string[]) => void, onHover?: (hovering: boolean) => void): () => void {
  if (!inTauri) return () => {};
  let unlisten: UnlistenFn | null = null;
  let cancelled = false;
  getCurrentWebview()
    .onDragDropEvent((e) => {
      const p = e.payload;
      if (p.type === "over" || p.type === "enter") onHover?.(true);
      else if (p.type === "leave") onHover?.(false);
      else if (p.type === "drop") {
        onHover?.(false);
        handler(p.paths);
      }
    })
    .then((u) => {
      if (cancelled) u();
      else unlisten = u;
    });
  return () => {
    cancelled = true;
    unlisten?.();
  };
}

/** A URL the webview can display for a local file path or a web URL. */
export function assetUrl(pathOrUrl: string | null | undefined): string | null {
  if (!pathOrUrl) return null;
  if (/^(https?:|data:|blob:)/i.test(pathOrUrl)) return pathOrUrl;
  return inTauri ? convertFileSrc(pathOrUrl) : null;
}

export const windowControls = {
  minimize: () => (inTauri ? getCurrentWindow().minimize() : Promise.resolve()),
  close: () => (inTauri ? getCurrentWindow().close() : Promise.resolve()),
};
