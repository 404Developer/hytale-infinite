// Branding in one place. Rename the launcher here (and in src-tauri/tauri.conf.json).
//
// Hytale EULA §3.6: "Hytale" may be used descriptively (e.g. "Mod for Hytale"), but Hypixel
// Studios' logos and trade dress may not be used in a way that suggests the product is official.
// That's why the launcher has its own logo, art and colours, and always shows the disclaimer.

export const BRAND = {
  name: "Hytale: Infinite",
  disclaimer: "Unofficial launcher · Not affiliated with Hypixel Studios",
  /** Default accent colours, from the emblem: its cyan glow and its brass (packs can override
   * them with branding.accent / accentAlt). */
  accent: "#36d6cb",
  accentAlt: "#f0bb5c",
  /** Community links shown when vanilla Hytale is selected. Set these to your own. */
  discordUrl: null as string | null,
  websiteUrl: null as string | null,
  curseforgeKeyHelpUrl: "https://console.curseforge.com/",
};
