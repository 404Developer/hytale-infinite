// Mirrors the serde types in crates/infinite-core and launcher/src-tauri/src/commands.rs.

export type LaunchPhase = "waiting-for-play" | "playing" | "finished";
/** What Hytale: Infinite is doing with the official launcher during a session. */
export type Assist = "off" | "starting" | "updating" | "sign-in" | "needs-you";
export type RestoreOutcome = "nothing-to-restore" | "restored" | "left-alone";
export type AfterLaunch = "keep-open" | "minimize";

export interface ProcessStatus {
  launcherRunning: boolean;
  gameRunning: boolean;
}

export interface GameInstall {
  patchline: string;
  gameDir: string;
  clientPath: string;
  serverJar: string | null;
  version: string | null;
}

export interface SessionView {
  target: string;
  phase: LaunchPhase;
  startedAt: number;
  switchedUserData: boolean;
  assist: Assist;
}

export interface LaunchStateEvent {
  session: SessionView | null;
  restored: RestoreOutcome | null;
}

export interface EnvironmentView {
  dataDir: string;
  dataDirExists: boolean;
  launcherPath: string | null;
  patchline: string;
  configuredUserDataDir: string | null;
  defaultUserDataDir: string;
  game: GameInstall | null;
  installedPatchlines: string[];
  processes: ProcessStatus;
  vanillaUserDataDir: string;
  session: SessionView | null;
}

export interface AppInfo {
  version: string;
  dataDir: string;
  instancesDir: string;
  buildHasCurseforgeKey: boolean;
  platform: string;
}

export interface Settings {
  hytaleDataDir: string | null;
  officialLauncherPath: string | null;
  curseforgeApiKey: string | null;
  packIndexes: string[];
  newsFeed: string | null;
  lastTarget: string | null;
  afterLaunch: AfterLaunch;
  maxConcurrentDownloads: number;
  includePrereleaseFiles: boolean;
  renameGameWindow: boolean;
  showMenuLogo: boolean;
}

export type ModSource =
  | { type: "curseforge"; projectId: number; fileId: number }
  | { type: "url"; url: string; fileName?: string }
  | { type: "file"; path: string }
  | { type: "local" };

export interface InstalledMod {
  key: string;
  fileName: string;
  enabled: boolean;
  origin: "pack" | "user";
  required: boolean;
  source: ModSource;
  name: string;
  version: string | null;
  category: string | null;
  description: string | null;
  authors: string[];
  hytaleId: string | null;
  iconUrl: string | null;
  website: string | null;
  sha1: string | null;
  size: number | null;
}

export interface ModView extends InstalledMod {
  present: boolean;
}

/** A mod that isn't made for the installed Hytale. */
export interface Misfit {
  id: string;
  key: string | null;
  name: string;
  version: string | null;
  why: "older" | "newer" | "needs-misfit";
  /** The Hytale it's made for or needs, or the name of the mod it needs. */
  detail: string;
}

/** Whether to play with the mods that don't fit the installed Hytale. */
export type PlayMisfits = "with" | "without";

/** How an instance's mods fit the installed Hytale. */
export interface ModFit {
  game: string | null;
  misfits: Misfit[];
  /** What the player chose to do about them, if they did. */
  play: PlayMisfits | null;
}

export interface LaunchOptions {
  /** Play even if some mods are missing. */
  force?: boolean;
  /** The Hytale Launcher has updated Hytale already. */
  upToDate?: boolean;
}

export type PackOrigin =
  | { kind: "url"; url: string }
  | { kind: "archive"; path: string }
  | { kind: "folder"; path: string };

export interface InstalledPack {
  id: string;
  name: string;
  version: string;
  origin: PackOrigin | null;
  installedAt: number;
}

export interface ResolvedBranding {
  logo: string | null;
  background: string | null;
  icon: string | null;
  accent: string | null;
  accentAlt: string | null;
}

export interface PackLinks {
  website?: string | null;
  discord?: string | null;
  source?: string | null;
  issues?: string | null;
}

export interface InstanceSummary {
  id: string;
  name: string;
  pack: InstalledPack | null;
  modCount: number;
  enabledModCount: number;
  missingModCount: number;
  createdAt: number;
  lastPlayed: number | null;
  branding: ResolvedBranding;
  summary: string | null;
  links: PackLinks;
  news: string | null;
}

export interface InstanceDetail extends InstanceSummary {
  mods: ModView[];
  paths: { root: string; userData: string; mods: string; disabledMods: string };
  busy: boolean;
  playing: boolean;
}

export type ProgressStage = "resolving" | "downloading" | "installing" | "done" | "failed";

export interface ProgressUpdate {
  task: string;
  stage: ProgressStage;
  message: string;
  done: number;
  total: number;
  bytesDone: number;
  bytesTotal: number;
}

export interface NewsItem {
  title: string;
  summary?: string | null;
  image?: string | null;
  url?: string | null;
  date?: string | null;
}

export interface CfCategory {
  id: number;
  name: string;
  slug: string;
  iconUrl: string | null;
  classId: number | null;
  parentCategoryId: number | null;
}

export interface CfFile {
  id: number;
  modId: number;
  displayName: string;
  fileName: string;
  releaseType: number;
  fileDate: string | null;
  fileLength: number;
  downloadCount: number;
  downloadUrl: string | null;
  gameVersions: string[];
}

export interface CfMod {
  id: number;
  name: string;
  slug: string;
  summary: string;
  downloadCount: number;
  links: { websiteUrl: string | null };
  logo: { thumbnailUrl: string | null; url: string | null } | null;
  authors: { id: number; name: string }[];
  categories: CfCategory[];
  latestFiles: CfFile[];
  dateModified: string | null;
  allowModDistribution: boolean | null;
}

export type SortField = "featured" | "popularity" | "lastUpdated" | "name" | "totalDownloads" | "releasedDate";

export interface SearchParams {
  query: string;
  categoryId?: number | null;
  sort: SortField;
  index: number;
  pageSize: number;
}

export interface SearchPage {
  data: CfMod[];
  pagination: { index: number; pageSize: number; resultCount: number; totalCount: number };
}

export interface CfStatus {
  configured: boolean;
  source: "settings" | "build" | "none";
}

export interface ManualDownload {
  modKey: string;
  name: string;
  fileName: string;
  pageUrl: string;
}

export interface AddModsReport {
  added: string[];
  updated: string[];
  skipped: string[];
  manualDownloads: ManualDownload[];
}

export interface InstallReport {
  instanceId: string;
  packVersion: string | null;
  added: string[];
  updated: string[];
  removed: string[];
  unchanged: number;
  keptUserFiles: string[];
  manualDownloads: ManualDownload[];
  warnings: string[];
}

export interface InstallOutcome {
  instance: InstanceSummary;
  report: InstallReport;
}

export interface PackIndexEntry {
  id: string;
  name: string;
  summary: string;
  authors: string[];
  icon: string | null;
  background: string | null;
  tags: string[];
  version: string;
  url: string;
  sha256: string | null;
  website: string | null;
  modCount: number | null;
}

export interface IndexResult {
  url: string;
  name: string;
  packs: PackIndexEntry[];
  error: string | null;
}

export interface PackUpdate {
  instanceId: string;
  packId: string;
  installed: string;
  latest: string;
  url: string;
  sha256: string | null;
}

export interface UserDataEntry {
  path: string;
  isDir: boolean;
  size: number;
}

export interface ExportOptions {
  id: string;
  name: string;
  version: string;
  summary: string;
  authors: string[];
  links: PackLinks;
  news?: string | null;
  accent?: string | null;
  accentAlt?: string | null;
  includePaths: string[];
  includeDisabled: boolean;
}

export interface BuiltArchive {
  path: string;
  warnings: string[];
}

export type OpenTarget =
  | { kind: "instance"; id: string }
  | { kind: "userData"; id: string }
  | { kind: "mods"; id: string }
  | { kind: "hytaleData" }
  | { kind: "launcherData" }
  | { kind: "vanillaUserData" };

export type PackSourceArg =
  | { kind: "url"; url: string }
  | { kind: "archive"; path?: string }
  | { kind: "folder"; path?: string };

export interface CmdError {
  code: string;
  message: string;
}

export const VANILLA = "vanilla";
