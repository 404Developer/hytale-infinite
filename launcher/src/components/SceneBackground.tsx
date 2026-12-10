import { useEffect, useRef, useState } from "react";
import airshipUrl from "../assets/airship/airship.webm";
import { assetUrl } from "../lib/api";
import { memoryUrl } from "../lib/media";
import { createScene } from "./scene";

/**
 * Full-window background: the pack's own background image if it has one, otherwise the
 * procedural voxel scene, which an airship tours now and then. The animation pauses while a dialog
 * covers it or the window is hidden.
 */
export function SceneBackground({
  accent,
  accentAlt,
  image,
  paused,
}: {
  accent: string;
  accentAlt: string;
  image?: string | null;
  paused?: boolean;
}) {
  const url = assetUrl(image);
  const [imageFailed, setImageFailed] = useState(false);
  useEffect(() => setImageFailed(false), [url]);

  if (url && !imageFailed) {
    return (
      <div className="scene" data-tauri-drag-region>
        <img className="scene-image" src={url} alt="" draggable={false} onError={() => setImageFailed(true)} />
        <div className="scene-shade" data-tauri-drag-region />
      </div>
    );
  }
  return <SceneCanvas accent={accent} accentAlt={accentAlt} paused={paused} />;
}

function SceneCanvas({ accent, accentAlt, paused }: { accent: string; accentAlt: string; paused?: boolean }) {
  const ref = useRef<HTMLCanvasElement>(null);
  const pausedRef = useRef(paused);
  pausedRef.current = paused;

  useEffect(() => {
    const canvas = ref.current;
    if (!canvas) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    const reduceMotion = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    // The airship: a looping video, drawn into the scene; none when the system asks for less motion.
    let airship: HTMLVideoElement | null = null;
    if (!reduceMotion) {
      const video = document.createElement("video");
      video.muted = true;
      video.loop = true;
      video.playsInline = true;
      video.preload = "auto";
      airship = video;
      void memoryUrl(airshipUrl).then((url) => {
        if (airship === video) video.src = url;
      });
    }
    const scene = createScene(accent, accentAlt, () =>
      airship && airship.readyState >= HTMLMediaElement.HAVE_CURRENT_DATA ? airship : null,
    );
    let dpr = 1;
    let raf = 0;
    let last = 0;
    const start = performance.now();

    const draw = (now: number) => {
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      scene.draw(ctx, reduceMotion ? 12 : (now - start) / 1000);
    };
    const resize = () => {
      const rect = canvas.getBoundingClientRect();
      dpr = Math.min(2, window.devicePixelRatio || 1);
      const w = Math.max(1, Math.round(rect.width));
      const h = Math.max(1, Math.round(rect.height));
      canvas.width = Math.round(w * dpr);
      canvas.height = Math.round(h * dpr);
      scene.layout(w, h);
      draw(performance.now());
    };
    const frame = (now: number) => {
      raf = requestAnimationFrame(frame);
      const still = pausedRef.current || document.hidden;
      // The airship's video plays only while the ship is in a sky that's moving.
      if (airship) {
        const flying = !still && scene.airshipFlying((now - start) / 1000);
        if (flying && airship.paused) void airship.play().catch(() => {});
        else if (!flying && !airship.paused) airship.pause();
      }
      // ~30 fps is plenty for a slow ambient scene and keeps the launcher light on power.
      if (still || now - last < 33) return;
      last = now;
      draw(now);
    };

    resize();
    const ro = new ResizeObserver(resize);
    ro.observe(canvas);
    if (!reduceMotion) raf = requestAnimationFrame(frame);
    return () => {
      cancelAnimationFrame(raf);
      ro.disconnect();
      if (airship) {
        airship.pause();
        airship.removeAttribute("src");
        airship.load();
        airship = null;
      }
    };
  }, [accent, accentAlt]);

  return (
    <div className="scene" data-tauri-drag-region>
      <canvas ref={ref} className="scene-canvas" data-tauri-drag-region />
      <div className="scene-shade" data-tauri-drag-region />
    </div>
  );
}
