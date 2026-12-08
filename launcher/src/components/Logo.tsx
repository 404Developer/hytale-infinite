import { useEffect, useState } from "react";
import { assetUrl } from "../lib/api";
import { BRAND } from "../brand";

/**
 * Top-left logo. Packs can ship their own (`branding.logo`); otherwise the launcher's original
 * "INFINITE" wordmark is drawn. (No Hytale logo or artwork is used: see brand.ts.)
 */
export function Logo({ image, alt }: { image?: string | null; alt?: string }) {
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
    <div className="logo" data-tauri-drag-region aria-label={BRAND.name}>
      <svg className="logo-svg" viewBox="0 0 320 112" width="300" height="105" aria-hidden="true">
        <defs>
          <linearGradient id="logo-fill" x1="0" y1="0" x2="0" y2="1">
            <stop offset="0" stopColor="#ffffff" />
            <stop offset="0.38" style={{ stopColor: "var(--accent-2)" }} />
            <stop offset="1" style={{ stopColor: "var(--accent)" }} />
          </linearGradient>
          <linearGradient id="logo-shine" x1="0" y1="0" x2="0" y2="1">
            <stop offset="0" stopColor="#ffffff" stopOpacity="0.75" />
            <stop offset="1" stopColor="#ffffff" stopOpacity="0" />
          </linearGradient>
        </defs>
        {/* Extruded depth */}
        {[7, 6, 5, 4, 3, 2].map((d) => (
          <text key={d} x="160" y={76 + d} className="logo-word logo-depth" textLength="300" lengthAdjust="spacingAndGlyphs">
            {BRAND.logoWord}
          </text>
        ))}
        <text x="160" y="76" className="logo-word logo-outline" textLength="300" lengthAdjust="spacingAndGlyphs">
          {BRAND.logoWord}
        </text>
        <text x="160" y="76" className="logo-word" fill="url(#logo-fill)" textLength="300" lengthAdjust="spacingAndGlyphs">
          {BRAND.logoWord}
        </text>
        <clipPath id="logo-top-half">
          <rect x="0" y="0" width="320" height="50" />
        </clipPath>
        <text
          x="160"
          y="76"
          className="logo-word"
          fill="url(#logo-shine)"
          clipPath="url(#logo-top-half)"
          textLength="300"
          lengthAdjust="spacingAndGlyphs"
          opacity="0.45"
        >
          {BRAND.logoWord}
        </text>
        <g className="logo-ribbon">
          <rect x="84" y="88" width="152" height="20" rx="4" />
          <text x="160" y="102.5">
            {BRAND.tagline.toUpperCase()}
          </text>
        </g>
      </svg>
    </div>
  );
}
