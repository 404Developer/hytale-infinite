# Architecture

```text
hytale-infinite/
├── crates/
│   ├── infinite-core/     all launcher logic, no UI (Rust library, unit + integration tests)
│   └── infinite-pack/     command-line tool for pack makers (validate / build / index-entry)
├── launcher/              the desktop app
│   ├── src-tauri/         Tauri 2 shell: commands, events, process watcher (Rust)
│   └── src/               UI: React 19 + TypeScript + Vite
├── packs/hytale-infinite/ the official pack (source of the published pack.json)
├── pack-index/index.json  the official pack list (the launcher's default)
├── news/news.json         news feed for the official pack
└── docs/
```

## Ground rules (Hytale EULA)

Hytale's EULA says the game may only be installed and authenticated through the official Hytale
Launcher, and Hypixel Studios' names, logos and trade dress may not be used in a way that suggests a
product is official. The design follows from that:

- **No game files.** We never download, copy or redistribute Hytale, and never change its code.
  Installing and updating the game happens in the official launcher. The one change to the player's
  own copy is the menu logo (below), undone when the game closes.
- **No accounts.** We never see, store or forward Hytale credentials or tokens, and there is no
  offline mode. Sign-in happens in the official launcher.
- **Own branding.** The layout follows the official launcher so it feels familiar, but the logo, art,
  icon and colours are our own, and the UI always says it's unofficial.
- **Hytale's window and menu (Windows, optional).** While the official Hytale: Infinite pack plays,
  the game's window is retitled "Hytale: Infinite", and its main menu plays our animated logo in place
  of Hytale's. The home page's layout file is changed in the player's own copy as the game starts,
  with our own image added, and put back exactly when it exits. That's a mod as the EULA allows
  (§3.1); nothing of Hytale's is shipped (§3.3). Plain Hytale and every other pack keep Hytale's own
  title and logo. Both are on by default and can be turned off in Settings.
- **Mods come from their authors.** Packs reference CurseForge files by id; the launcher downloads them
  through the CurseForge API and respects authors who opt out of third-party downloads.

## How launching works

The official launcher gives the game one `UserData` folder per patchline (mods, worlds, settings,
caches) and keeps track of it itself: it records it as `user_data` in `%APPDATA%\Hytale\patchline.json`
and rewrites that file whenever it starts, so it can't be pointed elsewhere. Each instance has a
`UserData` folder of its own, and for a play session its **pack folders** (`Mods`, `Saves` and
`Configs`) stand in for the player's own (`pack_folders.rs`):

1. **Check.** The game must not be running and no other session may be on.
2. **Record.** Write `state/launch-session.json` first, so whatever happens next can be undone.
3. **Link.** In the game's `UserData`, move the player's `Mods`, `Saves` and `Configs` into
   `Parked by Hytale Infinite` (a rename: nothing is copied or deleted) and put links to the
   instance's folders in their place: directory junctions on Windows (no admin rights needed),
   symlinks elsewhere. Settings, keybinds, the server list, prefabs and caches stay the player's own.
4. **Start.** On Windows the official launcher is started hidden, moved off-screen and only then
   shown, so it never appears. Its page is read through UI Automation (the way a screen reader reads
   it) and its **Play** button pressed, after **Update** when there is one (`official_launcher.rs`,
   `autoplay.rs`). An official launcher that is already open is driven as it is, or restarted once
   if it shows a page without Play. When it needs the player (to sign in, or because nothing
   happens), it is brought on screen and the session card says why; after signing in, Play is still
   pressed for them. Once the game runs, the official launcher is closed. On other systems the
   official launcher opens normally and the player presses Play.
5. **Watch.** Every 2 seconds the app checks whether `hytale-launcher` and `HytaleClient` are
   running. The window can't be closed meanwhile (it minimizes).
6. **Mods on in every world.** Hytale starts single-player worlds with every mod off unless the
   world's own `config.json` turns it on (`"Mods": { "Group:Name": { "Enabled": true } }`), and
   players normally tick each mod in each world's settings. An instance's mods are its pack, so the
   launcher does it (`world_mods.rs`): before the game starts it switches the instance's mods on in
   all of its worlds, and while the game runs it looks at the worlds every 100 ms, so a world made
   meanwhile, or one whose settings the game saved over ours, gets them too. Mods turned off in the
   launcher are switched off. Nothing else in the file changes. Plain Hytale's worlds are never
   touched.
7. **Restore.** Once the game has exited (or the official launcher was closed without it) for 3
   polls in a row, the links are removed and the player's folders moved back. Only links that point
   into `instances\` are ever removed. If a new folder took the place of one of the player's
   meanwhile, theirs stays parked and the player is told where it is.
8. **Recover.** If the app crashes or the PC restarts mid-session, the session file is found at the
   next start and the restore runs then. Leftover links are also cleared before every launch.

Unmodded Hytale is a launch target too: it plays with the player's own folders.

This stays within the EULA: the official launcher still installs, updates and signs in, and it starts
the game itself. Hytale: Infinite only presses its buttons, as a player would, and never sees an
account token.

## Hytale's window and menu (Windows)

While the official pack plays, the app's `game_window.rs` follows the game. Other launches leave
the game as it is (and take off a logo that an interrupted session left behind):

- **Title** (`infinite_core::game_window`). The window is retitled "Hytale: Infinite" through
  `WM_SETTEXT`, the way any program can retitle another's window.
  Hytale's own title is compiled into `HytaleClient.exe`, so it can only change once the window
  exists. From the moment the game's process appears, its windows are looked for every 15 ms,
  including hidden ones SDL makes for it (but not SDL's own "SDL_app" helpers), and the rename is
  sent at once. The game applies it when it first handles its window messages, about 0.6 s after its
  window shows (measured with Hytale 0.7.7). The title is checked again every 100 ms.
- **Menu logo** (`infinite_core::menu_logo`). Hytale's home page, `MainMenu/HomePage.ui` among the
  game's interface files, draws its logo as `Group #Logo` with a background image, and its menus can
  play sprite sheets (`Sprite`, as its loading spinner does). The game reads its interface files once,
  as it starts (it logs `Interface loaded.` a few seconds in). So the moment its process appears
  (checked every 100 ms, by which time the official launcher is done with the files), `#Logo` is
  shrunk to nothing, in case the game changes its picture at runtime, and a group of ours plays our
  sheet in its place. The sheet goes beside Hytale's own in `BigSpriteSheets`:
  `launcher/src-tauri/assets/menu-logo@2x.png`, 84 frames of the logo loop at 12 fps, made by
  `launcher/scripts/menu-logo-sheet.mjs`. The changed page carries Hytale's original group,
  hex-encoded in a comment. So when the game exits, the page is put back byte for byte and our image
  removed, and after a crash the same happens at the next start. Hytale started from the official
  launcher shows its own logo.

## Data on disk

```text
%APPDATA%\HytaleInfinite\
├── settings.json
├── state\
│   └── launch-session.json        the running session (crash recovery)
├── cache\
│   ├── files\<sha1|sha256>        content-addressed download cache, shared by all instances
│   └── tmp\                       staging for pack installs
└── instances\<id>\
    ├── instance.json              mod list, on/off state, pack version, override hashes
    ├── pack\                      copy of the installed pack.json and its branding images
    ├── UserData\                  linked into the game's UserData while this instance plays
    │   ├── Mods\                  mods that are ON
    │   ├── Saves\                 worlds
    │   └── Configs\               configs
    └── disabled-mods\             mods that are OFF (moved out of Mods)
```

Turning a mod off moves its file from `UserData\Mods` to `disabled-mods`, so the game never sees it.
Mod keys are `pack:<mod id>` (pack mods), `cf:<project id>` (added from CurseForge) and
`local:<file name>` (added from disk).

## Installing and updating packs

`pack_install::apply_pack` does both:

1. Stage the pack: a folder (used as is), a `.infpack` (extracted with path checks) or a URL
   (`.infpack` or bare `pack.json`, verified against the index's `sha256`).
2. Plan every mod: unchanged mods are skipped; new or changed ones are resolved (CurseForge file info,
   URLs, files in the pack).
3. **Download everything first**, in parallel, into the cache, with hash checks and retries. Nothing in
   the instance changes until every download has succeeded, so a failed update leaves the instance
   playable.
4. Apply: place files, carry over each player's on/off choice (required mods are forced on), remove
   pack mods the new version dropped, leave player-added mods alone.
5. Copy overrides, keeping files the player edited (tracked by hash).
6. Save `instance.json` and a copy of `pack.json`.

CurseForge files whose authors disallow third-party downloads come back as *manual downloads*: the UI
links to each file's page and imports the files from Downloads/Desktop (matched by name and hash).

## The app (`launcher/src-tauri`)

- `commands.rs`: the API the UI calls (`invoke`). Errors are `{ code, message }`; the UI uses `code`
  for flows like *gameNotInstalled* or *missingMods*.
- `state.rs`: shared state, a per-instance operation lock (operations on one instance never overlap),
  and progress events throttled to 10 per second.
- `watcher.rs`: the 2-second loop that tracks the session and the Hytale processes.
- `autoplay.rs` (Windows): drives the official launcher out of sight for one-click Play.
- `game_window.rs` (Windows): retitles the game's window and builds our logo into its main menu
  while the official pack runs (see above).
- `world_mods.rs`: switches an instance's mods on in its worlds before the game starts, and keeps
  them on in new worlds while it runs (see *How launching works*).
- Events to the UI: `progress`, `launch-state`, `processes`, `instances-changed`, `open-pack-file`
  (a `.infpack` opened while the app runs), `close-blocked`.
- Single instance: opening a `.infpack` while the app runs hands it to the open window.

## The UI (`launcher/src`)

- `lib/api.ts`: typed wrappers for every command and event. Outside Tauri (plain `pnpm dev` in a
  browser) it uses `lib/mock.ts`, an in-memory backend, so the UI can be worked on anywhere.
- `lib/store.tsx`: app state (instances, selected target, session, progress, toasts, open panel) and
  the pack's accent colours as CSS variables.
- `components/`: the home screen, laid out like the official launcher at 1024×640: logo, news cards,
  target picker, Play button, footer, and the animated background (`scene.ts`, procedural, no assets).
  `AnimatedLogo.tsx` plays the emblem's intro once, then its loop (the loop's first frame is the
  intro's last), from the videos in `assets/logo/`, or a still image when the system asks for less
  motion. News cards and pack banners without pictures of their own get small pixel-art scenes in
  the background's style (`pixelArt.ts`, drawn by `CardArt.tsx`): the airship, an anvil, a pile of
  blocks, a telescope, or an island seeded by the pack.
- The look comes from the emblem (top of `App.css`): brass frames on deep teal, with the accent's
  cyan kept for what can be done (Play, toggles, progress, the tab you're on) and gold for links
  and updates. Framed things have cut corners instead of rounded ones, controls are solid rather
  than frosted, and titles are set in Lilita One.
- `lib/taskbar.ts`: the taskbar button's progress bar (downloads, launching), a flash when the
  official launcher needs the player, and a badge while Hytale runs.
- `panels/`: the mod manager (mods / CurseForge / instance settings), modpacks, export and settings.

## Testing

```sh
cargo test -p infinite-core      # pack format, installs/updates/export round trip, launch/restore, etc.
cargo clippy --workspace --all-targets
cd launcher && pnpm build         # type-check + bundle the UI
```
