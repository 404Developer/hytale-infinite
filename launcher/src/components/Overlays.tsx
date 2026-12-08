import { useEffect, useState } from "react";
import { CircleAlert, CircleCheck, Gamepad2, Hourglass, Info, PackageX, RotateCcw, TriangleAlert, X } from "lucide-react";
import { api, toCmdError } from "../lib/api";
import { useLauncher } from "../lib/store";
import { VANILLA } from "../lib/types";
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

/** Bottom-right cards: the running launch session and any downloads in progress. */
export function ActivityDock() {
  const { session, instances, env, progress, reportError, toast } = useLauncher();
  const now = useNow(15000, !!session);
  const [restoring, setRestoring] = useState(false);
  const tasks = Object.values(progress);
  if (!session && tasks.length === 0) return null;

  const name = !session ? "" : session.target === VANILLA ? "Hytale" : (instances.find((i) => i.id === session.target)?.name ?? session.target);
  const officialOpen = env?.processes.launcherRunning ?? false;
  const gameOpen = env?.processes.gameRunning ?? false;

  const restore = async () => {
    setRestoring(true);
    try {
      await api.restoreOfficialLauncher();
    } catch (e) {
      const err = toCmdError(e);
      if (err.code === "stillRunning") toast({ kind: "info", title: "Still running", body: err.message });
      else reportError(e, "Couldn't restore the Hytale Launcher");
    } finally {
      setRestoring(false);
    }
  };

  return (
    <div className="dock">
      {session && (
        <div className="dock-card session-card">
          <div className="session-icon">{session.phase === "playing" ? <Gamepad2 size={20} /> : <Hourglass size={19} />}</div>
          <div className="session-text">
            {session.phase === "playing" ? (
              <>
                <div className="dock-title">Playing {name}</div>
                <div className="dock-body">
                  {startedAgo(session.startedAt, now)}{" "}
                  {session.switchedUserData
                    ? "When you quit the game and the Hytale Launcher, everything is switched back."
                    : "Have fun!"}
                </div>
              </>
            ) : (
              <>
                <div className="dock-title">Press PLAY in the Hytale Launcher</div>
                <div className="dock-body">
                  {session.switchedUserData
                    ? `It's set up for ${name}. Sign in there if asked, then press PLAY.`
                    : "Sign in there if asked, then press PLAY."}
                </div>
              </>
            )}
            {!officialOpen && !gameOpen && session.switchedUserData && (
              <button className="linkish accent" onClick={restore} disabled={restoring}>
                {restoring ? <Spinner size={12} /> : <RotateCcw size={12} />} Restore the Hytale Launcher now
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
  const { launchProblem, clearLaunchProblem, launch, setPanel } = useLauncher();
  if (!launchProblem) return null;
  const { error, target } = launchProblem;
  const close = clearLaunchProblem;

  switch (error.code) {
    case "officialLauncherRunning":
      return (
        <Modal
          title="Close the Hytale Launcher first"
          icon={<TriangleAlert size={20} />}
          onClose={close}
          footer={
            <>
              <button className="btn" onClick={close}>
                Cancel
              </button>
              <button
                className="btn btn-primary"
                onClick={() => {
                  close();
                  launch();
                }}
              >
                Try again
              </button>
            </>
          }
        >
          <p>
            To play a modpack, Hytale: Infinite points the Hytale Launcher at that pack's own game folder. It can only
            do that while the Hytale Launcher is closed.
          </p>
          <p className="dim">Close the Hytale Launcher (check the system tray too), then press Try again.</p>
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
                  launch(true);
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
    default:
      return (
        <Modal title="Couldn't start Hytale" icon={<CircleAlert size={20} />} onClose={close}>
          <p>{error.message}</p>
        </Modal>
      );
  }
}
