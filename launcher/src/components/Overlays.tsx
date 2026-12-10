import { useEffect, useState, type ReactNode } from "react";
import {
  AppWindow,
  CircleAlert,
  CircleCheck,
  Gamepad2,
  Hourglass,
  Info,
  LogIn,
  PackageX,
  TriangleAlert,
  X,
} from "lucide-react";
import { api } from "../lib/api";
import { misfitReason, misfitTitle } from "../lib/modFit";
import { useLauncher } from "../lib/store";
import { VANILLA, type PlayMisfits, type SessionView } from "../lib/types";
import { Modal, ProgressLine, Spinner } from "./ui";

export function Toasts() {
  const { toasts, dismissToast } = useLauncher();
  return (
    <div className="toasts" aria-live="polite">
      {toasts.map((t) => (
        <div key={t.id} className={`toast toast-${t.kind}`}>
          <div className="toast-icon">
            {t.kind === "error" ? <CircleAlert size={18} /> : t.kind === "success" ? <CircleCheck size={18} /> : <Info size={18} />}
          </div>
          <div className="toast-text">
            <div className="toast-title">{t.title}</div>
            {t.body && <div className="toast-body">{t.body}</div>}
            {t.action && (
              <button
                className="linkish accent"
                onClick={() => {
                  t.action!.run();
                  dismissToast(t.id);
                }}
              >
                {t.action.label}
              </button>
            )}
          </div>
          <button className="icon-btn small" onClick={() => dismissToast(t.id)} aria-label="Dismiss">
            <X size={14} />
          </button>
        </div>
      ))}
    </div>
  );
}

function useNow(intervalMs: number, active: boolean): number {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    if (!active) return;
    const t = setInterval(() => setNow(Date.now()), intervalMs);
    return () => clearInterval(t);
  }, [intervalMs, active]);
  return now;
}

function startedAgo(fromUnix: number, now: number): string {
  const s = Math.max(0, Math.floor(now / 1000 - fromUnix));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  return h > 0 ? `Started ${h} h ${m} min ago.` : m > 0 ? `Started ${m} min ago.` : "Started just now.";
}

/** What the session card says, from the session's phase and what Infinite is doing about it. */
function sessionCopy(session: SessionView, name: string): { icon: ReactNode; title: string; body: string } {
  if (session.phase === "playing") {
    return {
      icon: <Gamepad2 size={20} />,
      title: `Playing ${name}`,
      body: session.switchedUserData ? "Your own mods and worlds come back when you quit." : "Have fun!",
    };
  }
  switch (session.assist) {
    case "starting":
      return { icon: <Spinner size={19} />, title: `Starting ${name}…`, body: "Hytale opens in a moment." };
    case "updating":
      return {
        icon: <Spinner size={19} />,
        title: "Updating Hytale",
        body: `The Hytale Launcher is installing an update. ${name} starts when it's done.`,
      };
    case "sign-in":
      return {
        icon: <LogIn size={19} />,
        title: "Sign in to Hytale",
        body: `Use the Hytale Launcher to sign in. ${name} starts right after.`,
      };
    case "needs-you":
      return {
        icon: <Hourglass size={19} />,
        title: "The Hytale Launcher needs you",
        body: `Finish there, then press PLAY to start ${name}.`,
      };
    default:
      return {
        icon: <Hourglass size={19} />,
        title: "Press PLAY in the Hytale Launcher",
        body: session.switchedUserData
          ? `It's ready for ${name}. Sign in there if asked, then press PLAY.`
          : "Sign in there if asked, then press PLAY.",
      };
  }
}

/** Bottom-right cards: the running launch session and any downloads in progress. */
export function ActivityDock() {
  const { session, instances, env, progress, reportError } = useLauncher();
  const now = useNow(15000, !!session);
  const tasks = Object.values(progress);
  if (!session && tasks.length === 0) return null;

  const name = !session ? "" : session.target === VANILLA ? "Hytale" : (instances.find((i) => i.id === session.target)?.name ?? session.target);
  const copy = session ? sessionCopy(session, name) : null;
  const officialOpen = env?.processes.launcherRunning ?? false;

  const showOfficial = async () => {
    try {
      await api.showOfficialLauncher();
    } catch (e) {
      reportError(e, "Couldn't show the Hytale Launcher");
    }
  };

  return (
    <div className="dock">
      {session && copy && (
        <div className="dock-card session-card">
          <div className="session-icon">{copy.icon}</div>
          <div className="session-text">
            <div className="dock-title">{copy.title}</div>
            <div className="dock-body">
              {session.phase === "playing" && `${startedAgo(session.startedAt, now)} `}
              {copy.body}
            </div>
            {session.phase !== "playing" && officialOpen && session.assist !== "off" && (
              <button className="linkish accent" onClick={showOfficial}>
                <AppWindow size={12} /> Show Hytale Launcher
              </button>
            )}
          </div>
        </div>
      )}
      {tasks.map((p) => (
        <div key={p.task} className={`dock-card progress-card ${p.stage === "failed" ? "failed" : ""}`}>
          <ProgressLine p={p} />
        </div>
      ))}
    </div>
  );
}

/** Launch errors that need a decision from the player. */
export function LaunchProblemDialog() {
  const { launchProblem, clearLaunchProblem, launch, playMisfits, instances, setPanel, reportError } = useLauncher();
  if (!launchProblem) return null;
  const { error, target, options, fit } = launchProblem;
  const close = clearLaunchProblem;

  // Mods that don't fit Hytale: remember what the player wants done with them, and go on.
  const play = async (misfits: PlayMisfits) => {
    close();
    try {
      await playMisfits(target, misfits);
      await launch(options, target);
    } catch (e) {
      reportError(e, "Couldn't start Hytale");
    }
  };

  switch (error.code) {
    case "modsDontFit":
      if (!fit || fit.misfits.length === 0) break;
      return (
        <Modal
          title={misfitTitle(fit)}
          subtitle={`You have Hytale ${fit.game}`}
          icon={<PackageX size={22} />}
          onClose={close}
          footer={
            <>
              <button className="btn" onClick={() => play("with")}>
                Play anyway
              </button>
              <button className="btn btn-primary" onClick={() => play("without")}>
                Play without them
              </button>
            </>
          }
        >
          <p>
            Mods made for another version of Hytale can crash the game or kick you out of your world.
            {instances.some((i) => i.id === target && i.pack) &&
              " Hytale: Infinite updates the pack's mods as soon as there are new ones."}
          </p>
          <div className="misfit-list">
            {fit.misfits.map((m) => (
              <div key={m.id} className="misfit">
                <span className="misfit-name truncate">{m.name}</span>
                {m.version && <span className="mod-version">{m.version}</span>}
                <span className="misfit-reason">{misfitReason(m)}</span>
              </div>
            ))}
          </div>
          <p className="dim mt-s">
            If you play without them, what you've built with them stays in your worlds, and works again once they're
            updated.
          </p>
        </Modal>
      );
    case "missingMods":
      return (
        <Modal
          title="Some mods are missing"
          icon={<PackageX size={20} />}
          onClose={close}
          footer={
            <>
              <button
                className="btn"
                onClick={() => {
                  close();
                  if (target !== VANILLA) setPanel({ kind: "instance", id: target, tab: "mods" });
                }}
              >
                Manage mods
              </button>
              <button
                className="btn btn-primary"
                onClick={() => {
                  close();
                  launch({ ...options, force: true }, target);
                }}
              >
                Play anyway
              </button>
            </>
          }
        >
          <p>{error.message}</p>
          <p className="dim">
            Mods that CurseForge can't hand out to other apps have to be downloaded by hand. Open the mod list to
            download them, or play without them.
          </p>
        </Modal>
      );
    case "gameNotInstalled":
      return (
        <Modal
          title="Install Hytale first"
          icon={<Info size={20} />}
          onClose={close}
          footer={
            <button className="btn btn-primary" onClick={close}>
              OK
            </button>
          }
        >
          <p>{error.message}</p>
          <p className="dim">
            Hytale is installed and kept up to date by the official Hytale Launcher. Hytale: Infinite never downloads
            game files itself.
          </p>
        </Modal>
      );
    case "officialLauncherNotFound":
      return (
        <Modal
          title="Hytale Launcher not found"
          icon={<TriangleAlert size={20} />}
          onClose={close}
          footer={
            <>
              <button
                className="btn"
                onClick={() => {
                  close();
                  setPanel({ kind: "settings" });
                }}
              >
                Set its location
              </button>
              <button
                className="btn btn-primary"
                onClick={() => {
                  close();
                  api.openUrl("https://hytale.com/").catch(() => {});
                }}
              >
                Get Hytale
              </button>
            </>
          }
        >
          <p>Hytale: Infinite starts the game through the official Hytale Launcher, which handles sign-in and updates.</p>
          <p className="dim">Install the Hytale Launcher, or tell us where it is in Settings.</p>
        </Modal>
      );
  }
  return (
    <Modal title="Couldn't start Hytale" icon={<CircleAlert size={20} />} onClose={close}>
      <p>{error.message}</p>
    </Modal>
  );
}
