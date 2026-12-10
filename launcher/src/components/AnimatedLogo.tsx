import { useCallback, useEffect, useRef, useState } from "react";
import introUrl from "../assets/logo/intro.webm";
import loopUrl from "../assets/logo/orbit.webm";
import stillUrl from "../assets/logo/still.webp";
import { memoryUrl, prefersReducedMotion } from "../lib/media";
import "./AnimatedLogo.css";

/*
 * Moments in intro.webm, in seconds (measured from its frames: re-measure if it changes). Its pieces
 * fly in from all round the frame until about 1.3 s, after which everything in it fits inside the
 * window at full size; it lights up and flashes until about 3.6 s, then holds still to its end at 5 s.
 */
/** The box starts easing up into place (`--anim-logo-intro` to none) while the emblem lights up. */
const SETTLE_AT = 1.4;
/** The loop takes over, rather than after the intro's still last second and a bit. */
const HANDOFF_AT = 3.7;

/**
 * Calls `onTime` with the video's time at every frame it shows, or at every time update where the
 * frames can't be watched. Returns the function that stops it.
 */
function watchTime(video: HTMLVideoElement, onTime: (seconds: number) => void): () => void {
  if (typeof video.requestVideoFrameCallback === "function") {
    let handle = 0;
    const frame: VideoFrameRequestCallback = (_now, meta) => {
      onTime(meta.mediaTime);
      handle = video.requestVideoFrameCallback(frame);
    };
    handle = video.requestVideoFrameCallback(frame);
    return () => video.cancelVideoFrameCallback(handle);
  }
  const update = () => onTime(video.currentTime);
  video.addEventListener("timeupdate", update);
  return () => video.removeEventListener("timeupdate", update);
}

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
 * The Hytale: Infinite emblem, animated: the intro once (if `intro`), then the airship flying round
 * the emblem, over and over (the same orbit as the game's menu logo). The loop starts where the intro
 * comes to rest, and the intro fades into it. A still image when the system asks for less motion.
 *
 * The box is the intro's frame, which leaves room round the emblem for the pieces that fly in and
 * for the airship's orbit. While the pieces fly in, the box takes the transform in `--anim-logo-intro`
 * (if its container sets one); once they're in, it eases out of it while the emblem lights up, so it
 * is in place before the loop takes over.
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
  // intro: the pieces fly in, the box held in its intro transform; settle: the intro plays on as the
  // box eases into place; fade: the loop plays under the intro's last frames as they fade; loop.
  const [phase, setPhase] = useState<"intro" | "settle" | "fade" | "loop">(intro ? "intro" : "loop");
  const introRef = useRef<HTMLVideoElement>(null);
  const loopRef = useRef<HTMLVideoElement>(null);
  const handedOff = useRef(false);
  const onIntroEndRef = useRef(onIntroEnd);
  // Hooks run on every render, in the same order: no `paused && usePageVisible()`.
  const visible = usePageVisible();
  const playing = !paused && visible;
  const introPlays = phase === "intro" || phase === "settle";

  useEffect(() => {
    onIntroEndRef.current = onIntroEnd;
  }, [onIntroEnd]);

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
    const video = introPlays ? introRef.current : loopRef.current;
    if (!video) return;
    if (playing) video.play().catch(() => {});
    else video.pause();
  }, [playing, introPlays, urls]);

  // The loop is loaded, at its first frame, which is the intro's at rest: it shows under the intro at
  // once, and plays as the intro fades over it, which hides the last few pixels of difference.
  const toLoop = useCallback(() => {
    if (handedOff.current) return;
    handedOff.current = true;
    onIntroEndRef.current?.();
    const loop = loopRef.current;
    if (!loop) return setPhase("loop");
    const start = () => {
      setPhase("fade");
      loop.play().catch(() => setPhase("loop"));
    };
    if (loop.readyState >= HTMLMediaElement.HAVE_CURRENT_DATA) start();
    else loop.addEventListener("loadeddata", start, { once: true });
  }, []);

  useEffect(() => {
    const video = introRef.current;
    if (!video || !introPlays) return;
    return watchTime(video, (t) => {
      if (t >= HANDOFF_AT) toLoop();
      else if (t >= SETTLE_AT) setPhase((p) => (p === "intro" ? "settle" : p));
    });
  }, [introPlays, toLoop, urls]);

  if (still) {
    return (
      <div className="anim-logo" role="img" aria-label={label}>
        <img className="anim-logo-media anim-logo-still" src={stillUrl} alt="" draggable={false} />
      </div>
    );
  }

  return (
    <div className={`anim-logo${phase === "intro" ? " intro" : ""}`} role="img" aria-label={label}>
      {urls ? (
        <>
          <video
            ref={loopRef}
            className={`anim-logo-media anim-logo-loop${introPlays ? " waiting" : ""}`}
            src={urls.loop}
            muted
            loop
            playsInline
            preload="auto"
          />
          {phase !== "loop" && (
            <video
              ref={introRef}
              className={`anim-logo-media${phase === "fade" ? " fading" : ""}`}
              src={urls.intro}
              muted
              playsInline
              preload="auto"
              onEnded={toLoop}
              onError={toLoop}
              onTransitionEnd={() => setPhase("loop")}
            />
          )}
        </>
      ) : (
        !intro && <img className="anim-logo-media anim-logo-still" src={stillUrl} alt="" draggable={false} />
      )}
    </div>
  );
}
