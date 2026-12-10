# Roadmap

## Now: the launcher (v0.1)

- [x] Home screen laid out like the official Hytale Launcher, with original branding
- [x] Play unmodded Hytale or any instance; sign-in and updates stay in the official launcher
- [x] Per-instance mods, worlds and configs; settings and keybinds stay the player's own
- [x] Turn pack mods on/off (required mods stay on); add mods from CurseForge or from disk
- [x] Install packs from pack lists, `.infpack` files, URLs or folders; update without losing choices
      or edited configs
- [x] Export any instance as a `.infpack`; `infinite-pack` CLI for pack makers
- [x] One-click Play: the official launcher is driven out of sight (Windows)
- [x] Crash-safe: the player's own mods and worlds always come back
- [x] Hytale updates: get the pack's new version, or ask before playing with mods made for an older
      Hytale
- [x] Animated logo and app icon; taskbar progress and a badge while Hytale runs
- [x] Hytale's window says "Hytale: Infinite", and its main menu plays our animated logo (Windows,
      optional)

## Next: verify against the real game

Hytale is in early access and its files change. Check on a real install:

- [x] Where the game's data folder comes from: the official launcher picks it per patchline and
      ignores changes to `user_data` in `patchline.json`, so instances link their folders in instead
- [ ] One-click Play on the official launcher's Update and Sign-in screens
- [ ] Which `UserData` folders mods keep their configs in (`Configs`?), to keep the pack folders right
- [ ] Menu logo after Hytale updates: it is skipped if the home page no longer has `Group #Logo`
- [ ] Per-world mod settings: Hytale turns mods on per world (off by default in singleplayer). Find
      where that's stored (`Saves/<world>/…`) and have the launcher switch an instance's mods on for its
      worlds, so pack mods work in new worlds without extra clicks
- [ ] Per-world mods (`Saves/<world>/mods`): show them in the mod list
- [ ] Confirm the CurseForge class id for Hytale mods (9137) and the API's file hashes
- [ ] Mod dependencies from each mod's `manifest.json` (`Dependencies`): warn when one is missing or off
- [ ] Game version from the install (currently read from `HytaleServer.jar`)

## Then: the Hytale: Infinite pack

- [ ] Pick the first set of CurseForge mods by theme (tech, magic, exploration, building, quality of
      life) and list them in `packs/hytale-infinite/pack.json`
- [ ] Shared configs in `overrides/` (balance, ore generation, loot)
- [ ] Our own mods: an `infinite-core` mod (shared APIs), a quest book, progression gating between
      mods, a guide/codex
- [ ] Starter world / spawn island shipped in `overrides/Saves`
- [ ] Release flow: tag → CI builds the `.infpack` (`infinite-pack build`), uploads it to the release,
      and updates `pack-index/index.json` with the new version and `sha256`

## Later

- [ ] Signed installer and launcher self-update (Tauri updater)
- [ ] Dedicated server packs (server mods + configs) from the same `pack.json`
- [ ] Mod update checks for player-added CurseForge mods
- [ ] Profiles inside an instance (mod presets)
- [ ] macOS and Linux, once Hytale and its launcher run there
- [ ] Translations
