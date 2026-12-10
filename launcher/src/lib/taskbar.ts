import { useEffect } from "react";
import { Image } from "@tauri-apps/api/image";
import { getCurrentWindow, ProgressBarStatus, UserAttentionType } from "@tauri-apps/api/window";
import { inTauri } from "./api";
import type * as T from "./types";

interface Bar {
  status: ProgressBarStatus;
  progress?: number;
}

const needsPlayer = (s: T.SessionView | null) => s?.assist === "sign-in" || s?.assist === "needs-you";

/** Downloads first, then launching; amber while the Hytale Launcher needs the player. */
function progressBar(progress: Record<string, T.ProgressUpdate>, session: T.SessionView | null, launching: boolean): Bar {
  const tasks = Object.values(progress);
  const running = tasks.filter((t) => t.stage !== "done" && t.stage !== "failed");
  if (running.length > 0) {
    const sum = (f: (t: T.ProgressUpdate) => number) => running.reduce((n, t) => n + f(t), 0);
    const bytesTotal = sum((t) => t.bytesTotal);
    const total = sum((t) => t.total);
    const fraction = bytesTotal > 0 ? sum((t) => t.bytesDone) / bytesTotal : total > 0 ? sum((t) => t.done) / total : null;
    if (fraction === null) return { status: ProgressBarStatus.Indeterminate };
    return { status: ProgressBarStatus.Normal, progress: Math.round(Math.min(1, Math.max(0, fraction)) * 100) };
  }
  if (needsPlayer(session)) return { status: ProgressBarStatus.Paused, progress: 100 };
  if (launching || session?.assist === "starting" || session?.assist === "updating") {
    return { status: ProgressBarStatus.Indeterminate };
  }
  if (tasks.some((t) => t.stage === "failed")) return { status: ProgressBarStatus.Error, progress: 100 };
  return { status: ProgressBarStatus.None };
}

let badge: Promise<Image> | null = null;

/** A small green "playing" badge for the corner of the taskbar button. */
function playingBadge(): Promise<Image> {
  badge ??= (async () => {
    const size = 32;
    const canvas = document.createElement("canvas");
    canvas.width = canvas.height = size;
    const g = canvas.getContext("2d");
    if (!g) throw new Error("no 2D canvas");
    g.beginPath();
    g.arc(16, 16, 15.5, 0, Math.PI * 2);
    g.fillStyle = "#061214";
    g.fill();
    g.beginPath();
    g.arc(16, 16, 13, 0, Math.PI * 2);
    g.fillStyle = "#34d27b";
    g.fill();
    g.beginPath();
    g.moveTo(12.5, 9.5);
    g.lineTo(23, 16);
    g.lineTo(12.5, 22.5);
    g.closePath();
    g.fillStyle = "#ffffff";
    g.fill();
    return Image.new(new Uint8Array(g.getImageData(0, 0, size, size).data.buffer), size, size);
  })();
  return badge;
}

/**
 * The launcher's taskbar button: a progress bar for downloads and launching, a flash when the
 * player is needed (`asking`, or the Hytale Launcher needs them), and a badge while Hytale runs.
 */
export function useTaskbar(
  progress: Record<string, T.ProgressUpdate>,
  session: T.SessionView | null,
  launching: boolean,
  asking: boolean,
) {
  const bar = progressBar(progress, session, launching);
  const barKey = `${bar.status}:${bar.progress ?? ""}`;
  useEffect(() => {
    if (!inTauri) return;
    const [status, value] = barKey.split(":");
    getCurrentWindow()
      .setProgressBar({ status: status as ProgressBarStatus, progress: value ? Number(value) : undefined })
      .catch(() => {});
  }, [barKey]);

  const attention = asking || needsPlayer(session);
  useEffect(() => {
    if (inTauri && attention) getCurrentWindow().requestUserAttention(UserAttentionType.Informational).catch(() => {});
  }, [attention]);

  const playing = session?.phase === "playing";
  useEffect(() => {
    if (!inTauri) return;
    const w = getCurrentWindow();
    (playing ? playingBadge().then((img) => w.setOverlayIcon(img)) : w.setOverlayIcon(undefined)).catch(() => {});
  }, [playing]);
}
