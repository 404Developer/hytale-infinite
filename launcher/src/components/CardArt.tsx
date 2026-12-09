import { useEffect, useRef } from "react";
import { useLauncher } from "../lib/store";
import { paintArt, type ArtKind } from "./pixelArt";

/** A pixel-art picture (see pixelArt.ts) filling its parent, lit with the accent or `tint`. */
export function CardArt({ kind, seed, tint }: { kind: ArtKind; seed?: number; tint?: string }) {
  const { accent } = useLauncher();
  const ref = useRef<HTMLCanvasElement>(null);
  const color = tint ?? accent;

  useEffect(() => {
    const canvas = ref.current;
    if (!canvas) return;
    // Layout size, not getBoundingClientRect: a dialog's opening animation scales it for a moment.
    const paint = () => {
      const width = canvas.clientWidth;
      const height = canvas.clientHeight;
      if (width > 0 && height > 0) {
        paintArt(canvas, kind, { accent: color, seed, width, height, dpr: Math.min(2, window.devicePixelRatio || 1) });
      }
    };
    paint();
    const ro = new ResizeObserver(paint);
    ro.observe(canvas);
    return () => ro.disconnect();
  }, [kind, seed, color]);

  return <canvas ref={ref} className="card-art" aria-hidden="true" />;
}
