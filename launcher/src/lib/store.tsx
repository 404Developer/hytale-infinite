import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { api, on, toCmdError } from "./api";
import { BRAND } from "../brand";
import { inkFor, isHexColor, shade } from "./format";
import * as T from "./types";

export type InstanceTab = "mods" | "browse" | "settings";

export type Panel =
  | { kind: "instance"; id: string; tab?: InstanceTab }
  | { kind: "packs"; file?: string }
  | { kind: "settings" }
  | { kind: "export"; id: string }
  | { kind: "newInstance" }
  | null;

export interface Toast {
  id: number;
  kind: "info" | "success" | "error";
  title: string;
  body?: string;
  action?: { label: string; run: () => void };
  sticky?: boolean;
}

/** A launch error that needs a decision (shown as a dialog). */
export interface LaunchProblem {
  target: string;
  error: T.CmdError;
  /** How it was being launched. */
  options: T.LaunchOptions;
  /** The mods that don't fit Hytale, when that's the problem. */
  fit: T.ModFit | null;
}

/** The launch errors that get a dialog. */
const LAUNCH_PROBLEMS = ["missingMods", "modsDontFit", "gameNotInstalled", "officialLauncherNotFound"];

interface LauncherCtx {
  ready: boolean;
  info: T.AppInfo | null;
  env: T.EnvironmentView | null;
  settings: T.Settings | null;
  instances: T.InstanceSummary[];
  target: string;
  targetInstance: T.InstanceSummary | null;
  session: T.SessionView | null;
  /** PLAY was pressed and the launch command hasn't answered yet. */
  launching: boolean;
  progress: Record<string, T.ProgressUpdate>;
  cfStatus: T.CfStatus | null;
  updates: T.PackUpdate[];
  /** How the selected instance's mods fit the installed Hytale. */
  modFit: T.ModFit | null;
  panel: Panel;
  toasts: Toast[];
  launchProblem: LaunchProblem | null;
  accent: string;
  accentAlt: string;
  setPanel(p: Panel): void;
  selectTarget(id: string): void;
  /** Play the selected target, or `id`. */
  launch(options?: T.LaunchOptions, id?: string): Promise<void>;
  /** Choose whether an instance plays with the mods that don't fit the installed Hytale. */
  playMisfits(id: string, play: T.PlayMisfits): Promise<T.ModFit>;
  clearLaunchProblem(): void;
  refreshEnv(): Promise<void>;
  refreshInstances(): Promise<void>;
  refreshSettings(): Promise<void>;
  refreshUpdates(): Promise<void>;
  saveSettings(s: T.Settings): Promise<void>;
  toast(t: Omit<Toast, "id">): void;
  dismissToast(id: number): void;
  reportError(e: unknown, title?: string): void;
}

const Ctx = createContext<LauncherCtx | null>(null);

export function useLauncher(): LauncherCtx {
  const c = useContext(Ctx);
  if (!c) throw new Error("useLauncher outside provider");
  return c;
}

export function LauncherProvider({ children }: { children: ReactNode }) {
  const [ready, setReady] = useState(false);
  const [info, setInfo] = useState<T.AppInfo | null>(null);
  const [env, setEnv] = useState<T.EnvironmentView | null>(null);
  const [settings, setSettings] = useState<T.Settings | null>(null);
  const [instances, setInstances] = useState<T.InstanceSummary[]>([]);
  const [target, setTarget] = useState<string>(T.VANILLA);
  const [session, setSession] = useState<T.SessionView | null>(null);
  const [progress, setProgress] = useState<Record<string, T.ProgressUpdate>>({});
  const [cfStatus, setCfStatus] = useState<T.CfStatus | null>(null);
  const [updates, setUpdates] = useState<T.PackUpdate[]>([]);
  const [modFit, setModFit] = useState<T.ModFit | null>(null);
  const [panel, setPanel] = useState<Panel>(null);
  const [toasts, setToasts] = useState<Toast[]>([]);
  const [launchProblem, setLaunchProblem] = useState<LaunchProblem | null>(null);
  const [launching, setLaunching] = useState(false);
  const toastId = useRef(1);
  const instancesRef = useRef<T.InstanceSummary[]>([]);
  instancesRef.current = instances;

  const toast = useCallback((t: Omit<Toast, "id">) => {
    const id = toastId.current++;
    setToasts((ts) => [...ts.slice(-3), { ...t, id }]);
    if (!t.sticky) setTimeout(() => setToasts((ts) => ts.filter((x) => x.id !== id)), t.kind === "error" ? 9000 : 5000);
  }, []);
  const dismissToast = useCallback((id: number) => setToasts((ts) => ts.filter((x) => x.id !== id)), []);
  const reportError = useCallback(
    (e: unknown, title = "Something went wrong") => {
      const err = toCmdError(e);
      toast({ kind: "error", title, body: err.message });
    },
    [toast],
  );

  const refreshEnv = useCallback(async () => {
    try {
      const e = await api.environment();
      setEnv(e);
      setSession(e.session);
    } catch (e) {
      reportError(e, "Couldn't read the Hytale installation");
    }
  }, [reportError]);

  const refreshInstances = useCallback(async () => {
    try {
      setInstances(await api.listInstances());
    } catch (e) {
      reportError(e, "Couldn't load instances");
    }
  }, [reportError]);

  const refreshSettings = useCallback(async () => {
    const [s, cf] = await Promise.all([api.getSettings(), api.cfStatus()]);
    setSettings(s);
    setCfStatus(cf);
  }, []);

  const refreshUpdates = useCallback(async () => {
    try {
      setUpdates(await api.checkPackUpdates());
    } catch {
      /* offline or no indexes: no update badges */
    }
  }, []);

  const saveSettings = useCallback(
    async (s: T.Settings) => {
      const saved = await api.saveSettings(s);
      setSettings(saved);
      setCfStatus(await api.cfStatus());
      await refreshEnv();
    },
    [refreshEnv],
  );

  const selectTarget = useCallback((id: string) => {
    setTarget(id);
    api.selectTarget(id).catch(() => {});
  }, []);

  const launchTarget = useCallback(
    async (options: T.LaunchOptions, id: string) => {
      setLaunching(true);
      try {
        const s = await api.launch(id, options);
        setSession(s);
      } catch (e) {
        const error = toCmdError(e);
        if (LAUNCH_PROBLEMS.includes(error.code)) {
          const fit = error.code === "modsDontFit" ? await api.getModFit(id).catch(() => null) : null;
          setLaunchProblem({ target: id, error, options, fit });
        } else {
          toast({ kind: "error", title: "Couldn't start Hytale", body: error.message });
        }
      } finally {
        setLaunching(false);
      }
    },
    [toast],
  );
  const launch = useCallback((options: T.LaunchOptions = {}, id = target) => launchTarget(options, id), [launchTarget, target]);

  const playMisfits = useCallback(
    async (id: string, play: T.PlayMisfits) => {
      const fit = await api.playMisfits(id, play);
      if (id === target) setModFit(fit);
      return fit;
    },
    [target],
  );

  // Initial load.
  useEffect(() => {
    (async () => {
      try {
        const [i, e, s, list, cf] = await Promise.all([
          api.appInfo(),
          api.environment(),
          api.getSettings(),
          api.listInstances(),
          api.cfStatus(),
        ]);
        setInfo(i);
        setEnv(e);
        setSession(e.session);
        setSettings(s);
        setInstances(list);
        setCfStatus(cf);
        const last = s.lastTarget;
        setTarget(e.session?.target ?? (last && (last === T.VANILLA || list.some((x) => x.id === last)) ? last : T.VANILLA));
        const pending = await api.takePendingOpen();
        if (pending) setPanel({ kind: "packs", file: pending });
      } catch (e) {
        reportError(e, "The launcher failed to start");
      } finally {
        setReady(true);
      }
      refreshUpdates();
    })();
  }, [reportError, refreshUpdates]);

  // Backend events.
  useEffect(() => {
    const offs = [
      on<T.LaunchStateEvent>("launch-state", (ev) => {
        setSession(ev.session);
        if (!ev.session) {
          refreshInstances();
          refreshEnv();
          if (ev.restored === "left-alone") {
            toast({
              kind: "info",
              title: "Some of your folders are still parked",
              body: 'New Mods or Saves folders appeared in your game data while you played, so your own are waiting in "Parked by Hytale Infinite" there.',
            });
          }
        }
      }),
      // Hytale was updated on the way, and the mods don't fit the new version.
      on<string>("launch-again", (id) => launchTarget({ force: true, upToDate: true }, id)),
      on<T.ProcessStatus>("processes", (p) => setEnv((e) => (e ? { ...e, processes: p } : e))),
      on<T.ProgressUpdate>("progress", (p) => {
        setProgress((all) => ({ ...all, [p.task]: p }));
        if (p.stage === "done" || p.stage === "failed") {
          setTimeout(
            () =>
              setProgress((all) => {
                if (all[p.task]?.stage !== p.stage) return all;
                const next = { ...all };
                delete next[p.task];
                return next;
              }),
            2500,
          );
        }
      }),
      on<null>("instances-changed", () => refreshInstances()),
      on<string>("open-pack-file", (path) => setPanel({ kind: "packs", file: path })),
      on<null>("close-blocked", () =>
        toast({
          kind: "info",
          title: "Still running",
          body: "Hytale: Infinite stays open while you play, to put your own mods and worlds back when you quit.",
        }),
      ),
    ];
    return () => offs.forEach((off) => off());
  }, [refreshEnv, refreshInstances, launchTarget, toast]);

  // The game may get installed or updated in the official launcher meanwhile.
  useEffect(() => {
    const onFocus = () => refreshEnv();
    window.addEventListener("focus", onFocus);
    const timer = setInterval(() => refreshEnv(), 20000);
    return () => {
      window.removeEventListener("focus", onFocus);
      clearInterval(timer);
    };
  }, [refreshEnv]);

  // Fall back to vanilla if the selected instance disappears.
  useEffect(() => {
    if (ready && target !== T.VANILLA && !instances.some((i) => i.id === target)) setTarget(T.VANILLA);
  }, [ready, target, instances]);

  // The mods may not fit the game any more once either is updated.
  const gameVersion = env?.game?.version;
  useEffect(() => {
    let stale = false;
    const set = (fit: T.ModFit | null) => !stale && setModFit(fit);
    if (target === T.VANILLA || !instances.some((i) => i.id === target)) set(null);
    else api.getModFit(target).then(set, () => set(null));
    return () => {
      stale = true;
    };
  }, [target, instances, gameVersion]);

  const targetInstance = useMemo(() => instances.find((i) => i.id === target) ?? null, [instances, target]);
  // Not the ones that have been installed since.
  const pendingUpdates = useMemo(
    () => updates.filter((u) => instances.some((i) => i.id === u.instanceId && i.pack?.version === u.installed)),
    [updates, instances],
  );
  const accent = isHexColor(targetInstance?.branding.accent) ? targetInstance!.branding.accent! : BRAND.accent;
  const accentAlt = isHexColor(targetInstance?.branding.accentAlt) ? targetInstance!.branding.accentAlt! : BRAND.accentAlt;

  useEffect(() => {
    const root = document.documentElement;
    root.style.setProperty("--accent", accent);
    root.style.setProperty("--accent-2", accentAlt);
    root.style.setProperty("--accent-ink", inkFor(accent));
    root.style.setProperty("--accent-2-ink", inkFor(accentAlt));
    root.style.setProperty("--accent-hover", shade(accent, 0.12));
    root.style.setProperty("--accent-press", shade(accent, -0.12));
  }, [accent, accentAlt]);

  const value: LauncherCtx = {
    ready,
    info,
    env,
    settings,
    instances,
    target,
    targetInstance,
    session,
    launching,
    progress,
    cfStatus,
    updates: pendingUpdates,
    modFit,
    panel,
    toasts,
    launchProblem,
    accent,
    accentAlt,
    setPanel,
    selectTarget,
    launch,
    playMisfits,
    clearLaunchProblem: () => setLaunchProblem(null),
    refreshEnv,
    refreshInstances,
    refreshSettings,
    refreshUpdates,
    saveSettings,
    toast,
    dismissToast,
    reportError,
  };
  return <Ctx.Provider value={value}>{children}</Ctx.Provider>;
}
