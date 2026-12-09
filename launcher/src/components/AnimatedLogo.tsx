import { useEffect, useRef, useState } from "react";
import introUrl from "../assets/logo/intro.webm";
import loopUrl from "../assets/logo/loop.webm";
import stillUrl from "../assets/logo/still.webp";
import "./AnimatedLogo.css";

/** Videos are fetched once and played from memory, so they loop cleanly however they're served. */
const inMemory = new Map<string, Promise<string>>();

function memoryUrl(url: string): Promise<string> {
  let p = inMemory.get(url);
  if (!p) {
    p = fetch(url)
      .then((r) => (r.ok ? r.blob() : Promise.reject(new Error(`HTTP ${r.status}`))))
      .then((b) => URL.createObjectURL(b))
      .catch(() => url);
    inMemory.set(url, p);
  }
  return p;
}

const prefersReducedMotion = () => window.matchMedia?.("(prefers-reduced-motion: reduce)").matches ?? false;

function usePageVisible() {
  const [visible, setVisible] = useState(() => !document.hidden);
  useEffect(() => {
    const update = () => setVisible(!document.hidden);
    document.addEventListener("visibilitychange", update);
    return () => document.removeEventListener("visibilitychange", update);
  }, []);
  return visible;
}

/**
 * The Hytale: Infinite emblem, animated: the intro once (if `intro`), then the airship loop, whose
 * first frame is the intro's last. A still image when the system asks for less motion.
 */
export function AnimatedLogo({
  intro,
  paused = false,
  onIntroEnd,
  label,
}: {
  intro: boolean;
  paused?: boolean;
  onIntroEnd?: () => void;
  label: string;
}) {
  const [still] = useState(prefersReducedMotion);
  const [urls, setUrls] = useState<{ intro: string; loop: string } | null>(null);
  const [phase, setPhase] = useState<"intro" | "loop">(intro ? "intro" : "loop");
  const introRef = useRef<HTMLVideoElement>(null);
  const loopRef = useRef<HTMLVideoElement>(null);
  // Hooks run on every render, in the same order: no `paused && usePageVisible()`.
  const visible = usePageVisible();
  const playing = !paused && visible;

  useEffect(() => {
    if (still) return;
    let live = true;
    void Promise.all([memoryUrl(introUrl), memoryUrl(loopUrl)]).then(([i, l]) => {
      if (live) setUrls({ intro: i, loop: l });
    });
    return () => {
      live = false;
    };
  }, [still]);

  useEffect(() => {
    const video = phase === "intro" ? introRef.current : loopRef.current;
    if (!video) return;
    if (playing) video.play().catch(() => {});
    else video.pause();
  }, [playing, phase, urls]);

  if (still) return <img className="anim-logo-media" src={stillUrl} alt={label} draggable={false} />;

  // The loop is already loaded and starts where the intro ends; it shows once it is playing.
  const toLoop = () => {
    onIntroEnd?.();
    const loop = loopRef.current;
    if (!loop) return setPhase("loop");
    loop.currentTime = 0;
    loop.play().then(
      () => setPhase("loop"),
      () => setPhase("loop"),
    );
  };

  return (
    <div className="anim-logo" role="img" aria-label={label}>
      {urls ? (
        <>
          <video
            ref={loopRef}
            className={`anim-logo-media${phase === "loop" ? "" : " waiting"}`}
            src={urls.loop}
            muted
            loop
            playsInline
            preload="auto"
          />
          {phase === "intro" && (
            <video
              ref={introRef}
              className="anim-logo-media"
              src={urls.intro}
              muted
              playsInline
              preload="auto"
              onEnded={toLoop}
              onError={toLoop}
            />
          )}
        </>
      ) : (
        !intro && <img className="anim-logo-media" src={stillUrl} alt="" draggable={false} />
      )}
    </div>
  );
}
