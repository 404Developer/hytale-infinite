// Branding in one place. Rename the launcher here (and in src-tauri/tauri.conf.json).
//
// Hytale EULA §3.6: "Hytale" may be used descriptively (e.g. "Mod for Hytale"), but Hypixel
// Studios' logos and trade dress may not be used in a way that suggests the product is official.
// That's why the launcher has its own logo, art and colours, and always shows the disclaimer.

export const BRAND = {
  name: "Hytale: Infinite",
  logoWord: "INFINITE",
  tagline: "A modpack for Hytale",
  disclaimer: "Unofficial launcher · Not affiliated with Hypixel Studios",
  /** Default accent colours (packs can override them with branding.accent / accentAlt). */
  accent: "#8b86ff",
  accentAlt: "#58d5ff",
  /** Community links shown when vanilla Hytale is selected. Set these to your own. */
  discordUrl: null as string | null,
  websiteUrl: null as string | null,
  curseforgeKeyHelpUrl: "https://console.curseforge.com/",
};
