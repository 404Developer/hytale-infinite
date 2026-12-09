import { useEffect, useState } from "react";
import { assetUrl } from "../lib/api";
import { BRAND } from "../brand";
import { AnimatedLogo } from "./AnimatedLogo";

/** The intro plays once per run of the launcher; after that, only the loop. */
let introDone = false;

/**
 * Top-left logo. Packs can ship their own (`branding.logo`); otherwise the animated Hytale: Infinite
 * emblem. (No Hypixel Studios logo or artwork is used: see brand.ts.)
 */
export function Logo({ image, alt, paused = false }: { image?: string | null; alt?: string; paused?: boolean }) {
  const url = assetUrl(image);
  const [failed, setFailed] = useState(false);
  useEffect(() => setFailed(false), [url]);

  if (url && !failed) {
    return (
      <div className="logo" data-tauri-drag-region>
        <img className="logo-image" src={url} alt={alt ?? ""} draggable={false} onError={() => setFailed(true)} />
      </div>
    );
  }
  return (
    <div className="logo logo-emblem" data-tauri-drag-region>
      <AnimatedLogo
        intro={!introDone}
        paused={paused}
        onIntroEnd={() => {
          introDone = true;
        }}
        label={BRAND.name}
      />
    </div>
  );
}
