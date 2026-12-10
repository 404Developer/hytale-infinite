// In-browser mock of the Rust backend, used when the UI runs outside Tauri (design previews).
import type * as T from "./types";

type Handler = (payload: unknown) => void;
const listeners = new Map<string, Set<Handler>>();

function emit(event: string, payload: unknown) {
  listeners.get(event)?.forEach((h) => h(payload));
}

const now = () => Math.floor(Date.now() / 1000);
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

let settings: T.Settings = {
  hytaleDataDir: null,
  officialLauncherPath: null,
  curseforgeApiKey: null,
  packIndexes: ["https://example.com/hytale-infinite/index.json"],
  newsFeed: null,
  lastTarget: "hytale-infinite",
  afterLaunch: "keep-open",
  maxConcurrentDownloads: 6,
  includePrereleaseFiles: false,
  renameGameWindow: true,
  showMenuLogo: true,
};

let session: T.SessionView | null = null;

// Previews of Hytale outgrowing the mods: `?hytale=0.8.0` has it happen before the launcher opens,
// `?hytale=0.8.0&late` while it's being launched.
const preview = new URLSearchParams(location.search);
const newHytale = preview.get("hytale");
let game = (!preview.has("late") && newHytale) || "0.7.7";
const playMisfits: Record<string, T.PlayMisfits> = {};

function modFit(id: string): T.ModFit {
  const outdated = game === "0.7.7" ? [] : (instanceMods[id] ?? []).filter((m, i) => m.enabled && i % 4 !== 2);
  return {
    game,
    misfits: outdated.slice(0, Number(preview.get("misfits") ?? 99)).map((m) => ({
      id: m.hytaleId ?? m.fileName,
      key: m.key,
      name: m.name,
      version: m.version,
      why: "older",
      detail: "0.7.7",
    })),
    play: playMisfits[id] ?? null,
  };
}

const modNames: [string, string, boolean, string][] = [
  ["Infinite Core", "Core", true, "Shared systems used by every Infinite mod."],
  ["Questline", "Progression", true, "Chapter-based quest book with rewards."],
  ["Deep Mining", "World", true, "New ore veins, deeper caverns and cave biomes."],
  ["Workshop Machines", "Tech", true, "Powered crushers, smelters and conveyors."],
  ["Arcane Circles", "Magic", true, "Rune-powered rituals and enchanting tables."],
  ["Sky Isles", "World", false, "Floating island biomes above the clouds."],
  ["Backpacks Plus", "Quality of Life", false, "Upgradeable backpacks with filters."],
  ["Minimap", "Quality of Life", false, "A compact minimap with waypoints."],
  ["Better Farming", "Farming", true, "Crop growth stages, sprinklers and seeds."],
  ["Creature Codex", "Creatures", true, "New creatures with drops and a field guide."],
  ["Storage Network", "Tech", true, "Connected storage terminals."],
  ["Cinematic Shaders", "Visual", false, "Optional post-processing presets."],
];

function makeMods(enabledOptional: boolean[]): T.ModView[] {
  let o = 0;
  return modNames.map(([name, category, required, description], i) => {
    const enabled = required ? true : (enabledOptional[o++] ?? true);
    return {
      key: `pack:${name.toLowerCase().replace(/\s+/g, "-")}`,
      fileName: `${name.replace(/\s+/g, "")}-1.${i}.0.jar`,
      enabled,
      origin: "pack",
      required,
      source: { type: "curseforge", projectId: 1000 + i, fileId: 5000 + i },
      name,
      version: `1.${i}.0`,
      category,
      description,
      authors: ["Infinite Team"],
      hytaleId: `Infinite:${name.replace(/\s+/g, "")}`,
      iconUrl: null,
      website: null,
      sha1: null,
      size: 120_000 + i * 31_337,
      present: true,
    };
  });
}

const instanceMods: Record<string, T.ModView[]> = {
  "hytale-infinite": makeMods([true, true, false, false]),
  "my-skyblock": makeMods([true, false, true, true]).slice(0, 3).map((m) => ({ ...m, origin: "user", required: false })),
};

let instances: T.InstanceSummary[] = [
  {
    id: "hytale-infinite",
    name: "Hytale: Infinite",
    pack: {
      id: "hytale-infinite",
      name: "Hytale: Infinite",
      version: "0.1.0",
      origin: { kind: "url", url: "https://example.com/hytale-infinite-0.1.0.infpack" },
      installedAt: now() - 86400,
    },
    modCount: 12,
    enabledModCount: 10,
    missingModCount: 0,
    createdAt: now() - 86400 * 3,
    lastPlayed: now() - 7200,
    branding: { logo: null, background: null, icon: null, accent: "#36d6cb", accentAlt: "#f0bb5c" },
    summary: "The official Hytale: Infinite pack: tech, magic, quests and exploration.",
    links: { website: "https://example.com", discord: "https://discord.gg/example" },
    news: null,
  },
  {
    id: "my-skyblock",
    name: "My Skyblock",
    pack: null,
    modCount: 3,
    enabledModCount: 3,
    missingModCount: 0,
    createdAt: now() - 86400,
    lastPlayed: null,
    branding: { logo: null, background: null, icon: null, accent: "#3fd29a", accentAlt: "#ffd36b" },
    summary: null,
    links: {},
    news: null,
  },
];

function env(): T.EnvironmentView {
  return {
    dataDir: "C:\\Users\\you\\AppData\\Roaming\\Hytale",
    dataDirExists: true,
    launcherPath: "C:\\Users\\you\\AppData\\Local\\Programs\\Hypixel Studios\\Hytale Launcher\\hytale-launcher.exe",
    patchline: "release",
    configuredUserDataDir: "C:\\Users\\you\\AppData\\Roaming\\Hytale\\UserData",
    defaultUserDataDir: "C:\\Users\\you\\AppData\\Roaming\\Hytale\\UserData",
    game: {
      patchline: "release",
      gameDir: "C:\\Users\\you\\AppData\\Roaming\\Hytale\\install\\release\\package\\game\\latest",
      clientPath: "",
      serverJar: null,
      version: game,
    },
    installedPatchlines: ["release"],
    processes: { launcherRunning: false, gameRunning: false },
    vanillaUserDataDir: "C:\\Users\\you\\AppData\\Roaming\\Hytale\\UserData",
    session,
  };
}

function detail(id: string): T.InstanceDetail {
  const inst = instances.find((i) => i.id === id);
  if (!inst) throw { code: "instanceNotFound", message: `Instance not found: ${id}` };
  const mods = instanceMods[id] ?? [];
  return {
    ...inst,
    modCount: mods.length,
    enabledModCount: mods.filter((m) => m.enabled).length,
    mods,
    paths: {
      root: `C:\\Users\\you\\AppData\\Roaming\\HytaleInfinite\\instances\\${id}`,
      userData: `C:\\Users\\you\\AppData\\Roaming\\HytaleInfinite\\instances\\${id}\\UserData`,
      mods: `C:\\Users\\you\\AppData\\Roaming\\HytaleInfinite\\instances\\${id}\\UserData\\Mods`,
      disabledMods: `C:\\Users\\you\\AppData\\Roaming\\HytaleInfinite\\instances\\${id}\\disabled-mods`,
    },
    busy: false,
    playing: session?.target === id,
  };
}

const cfNames = [
  "Better Backpacks", "Ore Excavation", "Torch Flicker", "Trading Posts", "Waystones of Orbis",
  "Fancy Furniture", "Storage Drawers", "Mob Health Bars", "Hearth & Home", "Lumber Jack",
  "Quick Stack", "Glider Wings",
];

function cfMod(i: number): T.CfMod {
  return {
    id: 9000 + i,
    name: cfNames[i % cfNames.length],
    slug: cfNames[i % cfNames.length].toLowerCase().replace(/\W+/g, "-"),
    summary: "A community mod for Hytale. This is mock data shown when the UI runs outside the app.",
    downloadCount: 1500 * (i + 1) ** 3,
    links: { websiteUrl: "https://www.curseforge.com/hytale" },
    logo: null,
    authors: [{ id: i, name: ["Ada", "Bram", "Cleo", "Dax"][i % 4] }],
    categories: [],
    latestFiles: [],
    dateModified: new Date(Date.now() - i * 86400000 * 3).toISOString(),
    allowModDistribution: i % 5 !== 3,
  };
}

async function runLaunch(target: string) {
  session = { target, phase: "waiting-for-play", startedAt: now(), switchedUserData: target !== "vanilla", assist: "starting" };
  emit("launch-state", { session, restored: null });
  emit("processes", { launcherRunning: true, gameRunning: false });
  await sleep(3000);
  if (!session) return;
  if (newHytale && game !== newHytale) {
    session = { ...session, assist: "updating" };
    emit("launch-state", { session, restored: null });
    await sleep(4000);
    game = newHytale;
    session = null;
    emit("launch-state", { session: null, restored: "restored" });
    emit("launch-again", target);
    return;
  }
  session = { ...session, phase: "playing", assist: "off" };
  emit("launch-state", { session, restored: null });
  emit("processes", { launcherRunning: false, gameRunning: true });
  await sleep(8000);
  if (!session) return;
  session = null;
  emit("processes", { launcherRunning: false, gameRunning: false });
  emit("launch-state", { session: null, restored: target !== "vanilla" ? "restored" : "nothing-to-restore" });
}

async function fakeProgress(task: string, label: string) {
  const total = 8;
  for (let i = 0; i <= total; i++) {
    emit("progress", {
      task,
      stage: i < total ? "downloading" : "done",
      message: i < total ? `Downloading ${label} (${i + 1}/${total})` : `${label} installed`,
      done: i,
      total,
      bytesDone: i * 1_200_000,
      bytesTotal: total * 1_200_000,
    } satisfies T.ProgressUpdate);
    await sleep(250);
  }
}

export const mock = {
  on(event: string, handler: Handler) {
    if (!listeners.has(event)) listeners.set(event, new Set());
    listeners.get(event)!.add(handler);
    return () => listeners.get(event)?.delete(handler);
  },

  async invoke(cmd: string, args: Record<string, unknown> = {}): Promise<unknown> {
    await sleep(60);
    switch (cmd) {
      case "app_info":
        return {
          version: "0.1.0",
          dataDir: "C:\\Users\\you\\AppData\\Roaming\\HytaleInfinite",
          instancesDir: "C:\\Users\\you\\AppData\\Roaming\\HytaleInfinite\\instances",
          buildHasCurseforgeKey: false,
          platform: "windows",
        } satisfies T.AppInfo;
      case "get_environment":
        return env();
      case "take_pending_open":
        return null;
      case "get_settings":
        return settings;
      case "save_settings":
        settings = args.settings as T.Settings;
        return settings;
      case "select_target":
        settings = { ...settings, lastTarget: args.target as string };
        return null;
      case "list_instances":
        return instances;
      case "get_instance":
        return detail(args.id as string);
      case "create_instance": {
        const name = (args.name as string) || "New Instance";
        const id = name.toLowerCase().replace(/\W+/g, "-");
        const inst: T.InstanceSummary = {
          id, name, pack: null, modCount: 0, enabledModCount: 0, missingModCount: 0, createdAt: now(),
          lastPlayed: null, branding: { logo: null, background: null, icon: null, accent: null, accentAlt: null },
          summary: null, links: {}, news: null,
        };
        instances = [...instances, inst];
        instanceMods[id] = [];
        emit("instances-changed", null);
        return inst;
      }
      case "rename_instance":
        instances = instances.map((i) => (i.id === args.id ? { ...i, name: args.name as string } : i));
        emit("instances-changed", null);
        return instances.find((i) => i.id === args.id);
      case "delete_instance":
        instances = instances.filter((i) => i.id !== args.id);
        emit("instances-changed", null);
        return null;
      case "set_mod_enabled": {
        const mods = instanceMods[args.id as string] ?? [];
        const m = mods.find((x) => x.key === args.key);
        if (m?.required && !args.enabled) throw { code: "modRequired", message: `${m.name} is required by the pack.` };
        if (m) m.enabled = args.enabled as boolean;
        return null;
      }
      case "set_mods_enabled": {
        const keys = new Set(args.keys as string[]);
        for (const m of instanceMods[args.id as string] ?? []) {
          if (keys.has(m.key) && !(m.required && !args.enabled)) m.enabled = args.enabled as boolean;
        }
        return null;
      }
      case "remove_mod":
        instanceMods[args.id as string] = (instanceMods[args.id as string] ?? []).filter((m) => m.key !== args.key);
        return null;
      case "add_local_mods":
      case "import_manual_downloads":
        return [];
      case "open_path":
      case "open_url":
        if (cmd === "open_url") window.open(args.url as string, "_blank");
        return null;
      case "cf_status":
        return { configured: true, source: "settings" } satisfies T.CfStatus;
      case "cf_search": {
        const p = args.params as T.SearchParams;
        const all = Array.from({ length: 40 }, (_, i) => cfMod(i)).filter((m) =>
          m.name.toLowerCase().includes((p.query || "").toLowerCase()),
        );
        return {
          data: all.slice(p.index, p.index + p.pageSize),
          pagination: { index: p.index, pageSize: p.pageSize, resultCount: Math.min(p.pageSize, all.length), totalCount: all.length },
        } satisfies T.SearchPage;
      }
      case "cf_categories":
        return ["Adventure", "Building", "Magic", "Quality of Life", "Technology", "World Gen"].map((name, i) => ({
          id: 100 + i, name, slug: name.toLowerCase(), iconUrl: null, classId: 9137, parentCategoryId: 9137,
        }));
      case "cf_mod_files":
        return [];
      case "cf_install": {
        const m = cfMod((args.projectId as number) - 9000);
        await fakeProgress(`mod:${args.id}`, m.name);
        (instanceMods[args.id as string] ??= []).push({
          key: `cf:${m.id}`, fileName: `${m.slug}.jar`, enabled: true, origin: "user", required: false,
          source: { type: "curseforge", projectId: m.id, fileId: 1 }, name: m.name, version: "1.0.0", category: null,
          description: m.summary, authors: m.authors.map((a) => a.name), hytaleId: null, iconUrl: null,
          website: m.links.websiteUrl, sha1: null, size: 99_000, present: true,
        });
        return { added: [m.name], updated: [], skipped: [], manualDownloads: [] } satisfies T.AddModsReport;
      }
      case "list_pack_index":
        return [
          {
            url: settings.packIndexes[0] ?? "",
            name: "Hytale: Infinite",
            error: null,
            packs: [
              { id: "hytale-infinite", name: "Hytale: Infinite", summary: "The official pack: tech, magic, quests and exploration.", authors: ["Infinite Team"], icon: null, background: null, tags: ["kitchen sink", "quests"], version: "0.2.0", url: "https://example.com/hytale-infinite-0.2.0.infpack", sha256: null, website: null, modCount: 142 },
              { id: "sky-islands", name: "Sky Islands", summary: "Start on a tiny island in the sky. Expand forever.", authors: ["Cleo"], icon: null, background: null, tags: ["skyblock"], version: "1.3.0", url: "https://example.com/sky-islands.infpack", sha256: null, website: null, modCount: 58 },
              { id: "cozy-orbis", name: "Cozy Orbis", summary: "Farming, cooking and decoration. No pressure.", authors: ["Bram"], icon: null, background: null, tags: ["cozy"], version: "0.9.1", url: "https://example.com/cozy.infpack", sha256: null, website: null, modCount: 34 },
            ],
          },
        ] satisfies T.IndexResult[];
      case "install_pack": {
        await fakeProgress("install", "pack");
        const inst = instances[0];
        return { instance: inst, report: { instanceId: inst.id, packVersion: "0.2.0", added: ["Sky Isles"], updated: [], removed: [], unchanged: 11, keptUserFiles: [], manualDownloads: [], warnings: [] } } satisfies T.InstallOutcome;
      }
      case "update_pack":
        await fakeProgress(`update:${(args.request as { id: string }).id}`, "update");
        instances = instances.map((i) => (i.id === "hytale-infinite" && i.pack ? { ...i, pack: { ...i.pack, version: "0.2.0" } } : i));
        emit("instances-changed", null);
        return { instanceId: "hytale-infinite", packVersion: "0.2.0", added: ["Sky Isles"], updated: ["Questline"], removed: [], unchanged: 10, keptUserFiles: [], manualDownloads: [], warnings: [] } satisfies T.InstallReport;
      case "check_pack_updates":
        return [{ instanceId: "hytale-infinite", packId: "hytale-infinite", installed: "0.1.0", latest: "0.2.0", url: "https://example.com/hytale-infinite-0.2.0.infpack", sha256: null }] satisfies T.PackUpdate[];
      case "list_user_data_entries":
        return [
          { path: "Saves/Starter Island", isDir: true, size: 4_200_000 },
          { path: "Mods/Infinite_Questline", isDir: true, size: 12_000 },
          { path: "Settings.json", isDir: false, size: 2_100 },
        ] satisfies T.UserDataEntry[];
      case "export_pack":
        await sleep(800);
        return "C:\\Users\\you\\Documents\\my-pack-1.0.0.infpack";
      case "build_pack_archive":
        return null;
      case "get_news":
        return [];
      case "get_mod_fit":
        return modFit(args.id as string);
      case "play_misfits":
        playMisfits[args.id as string] = args.play as T.PlayMisfits;
        return modFit(args.id as string);
      case "launch": {
        if (session) throw { code: "sessionActive", message: "Hytale is already being launched." };
        const fit = modFit(args.target as string);
        if (fit.misfits.length > 0 && !fit.play) {
          await sleep(700);
          throw { code: "modsDontFit", message: `These mods aren't made for Hytale ${game}.` };
        }
        void runLaunch(args.target as string);
        return session;
      }
      case "show_official_launcher":
        if (session && session.phase !== "playing") {
          session = { ...session, assist: "needs-you" };
          emit("launch-state", { session, restored: null });
        }
        return null;
      default:
        throw { code: "unknown", message: `mock: unknown command ${cmd}` };
    }
  },
};
