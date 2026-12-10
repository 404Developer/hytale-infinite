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
  Installing and updating the game happens in the official launcher. The only changes to the
  player's own copy are the menu logo and a note on the Mods tab (below), undone when the game
  closes.
- **No accounts.** We never see, store or forward Hytale credentials or tokens, and there is no
  offline mode. Sign-in happens in the official launcher.
- **Own branding.** The layout follows the official launcher so it feels familiar, but the logo, art,
  icon and colours are our own, and the UI always says it's unofficial.
- **Hytale's window and menus (Windows).** While the official Hytale: Infinite pack plays, the
  game's window is retitled "Hytale: Infinite", its main and pause menus play our animated logo in
  place of Hytale's, and a note on the Mods tab of its world settings says how the pack's mods are
  switched on. Three layout files are changed in the player's own copy as the game starts, with our
  own image and text added, and put back exactly when it exits. That's a mod as the EULA allows (§3.1);
  nothing of Hytale's is shipped (§3.3). Plain Hytale and every other pack keep Hytale's own look.
  The title and the logo are on by default and can be turned off in Settings.
- **Mods come from their authors.** Packs reference CurseForge files by id; the launcher downloads them
  through the CurseForge API and respects authors who opt out of third-party downloads.

## How launching works

The official launcher gives the game one `UserData` folder per patchline (mods, worlds, settings,
caches) and keeps track of it itself: it records it as `user_data` in `%APPDATA%\Hytale\patchline.json`
and rewrites that file whenever it starts, so it can't be pointed elsewhere. Each instance has a
`UserData` folder of its own, and for a play session its **pack folders** (`Mods`, `Saves` and
`Configs`) stand in for the player's own (`pack_folders.rs`):

1. **Check.** The game must not be running and no other session may be on. The instance's mods are
   checked against the installed Hytale (see *When Hytale updates*).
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
6. **Mods in the worlds.** Hytale starts single-player worlds with every mod off unless the
   world's own `config.json` turns it on (`"Mods": { "Group:Name": { "Enabled": true } }`), and its
   create screen starts every mod's box off. An instance's mods are its pack, so the launcher sets
   them up (`world_mods.rs`), keeping a record of what it has set up in each world
   (`world-mods.json`):
   - A new world with none of the mods on gets them all. One with some on (ticked while creating
     it) keeps that pick.
   - After that the world's choices are the player's: a mod unticked in its settings stays off.
   - A mod new to the instance (a pack update, or one the player added) comes on in every world.
   - A mod turned off in the launcher, or removed, goes off in the worlds that have it on, so none
     waits for it, and comes back on in those worlds when it returns. The same goes for a mod the
     player leaves out because it isn't made for the installed Hytale.
   - The All mods row (below) is on only in worlds where all of its mods are.

   To leave a few mods out of a new world without ticking every other one, each instance with two
   mods or more gets an **All mods** row (`infinite_core::all_mods`): a folder in its `Mods` holding
   only a `manifest.json` that depends on every other mod there, rewritten before each launch to
   match them. Hytale ticks a mod's dependencies when it's ticked, so ticking the row ticks every
   mod, and the player unticks the ones to leave out (Hytale then unticks the row as well, since it
   depends on them). Unticking the row leaves the other boxes as they are: Hytale unticks only the
   mods that depend on the one unticked, and if every mod depended on the row, unticking any one
   would untick them all. A world must never run the row with one of its mods off: Hytale's server
   then fails to start (measured with Hytale 0.7.7), hence the last rule. The row is left out of the
   instance's mod list, and so out of exported packs. (Hytale's create screen can't start with its
   boxes ticked instead: its code sets every box, whatever the layout says.)

   This runs on every world before the game starts, and while the game runs on each world whose
   settings change (looked at every 100 ms): Hytale's world server reads a new world's settings
   about 1.4 s after the world is made (measured with Hytale 0.7.7). Nothing else in the file
   changes, and plain Hytale's worlds are never touched.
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

## When Hytale updates

A mod's manifest says which versions of Hytale it's made for (`"ServerVersion": "^0.8.0"`). Hytale
loads a mod made for another version all the same, with no more than a line in its log, and the mod
then breaks on whatever Hytale changed: with mods made for 0.7.7, using a machine in 0.8.0 threw the
player out of their world. So the launcher looks first (`infinite_core::mod_fit`). It reads the
versions the way Hytale does; a mod that doesn't say which it's made for always fits.

1. **Get newer ones.** When one of a pack's mods doesn't fit, the launcher looks for a newer version
   of the pack in the pack lists, for 10 seconds at most, and installs it without asking. It doesn't
   if one of the pack's files isn't the one it installed: someone is working on that mod.
2. **Ask.** If some mods still don't fit, the launch stops with `modsDontFit` and the UI asks
   whether to play with them anyway or without them. The answer is kept in `instance.json`
   (`misfitChoice`) until Hytale's version changes or another mod doesn't fit, and can be changed on
   the instance's Mods tab.
3. **Leave out.** Mods left out stay in the `Mods` folder but go off in every world, together with
   the mods that need them, until they fit again. What was built with them stays: Hytale keeps
   blocks and items it doesn't know as they were. (Tested with Hytale 0.8.0: a world with all of our
   machines and a chest of our items, saved without the mods, then opened with them again.)

The official launcher may update Hytale on the way to starting it, so `autoplay.rs` looks again
right before it presses Play. If there's something to ask, it doesn't press it: it closes the
official launcher, ends the session and sends the UI `launch-again`, which launches the same target
from the top.

## Hytale's window and menu (Windows)

While the official pack plays, the app's `game_window.rs` follows the game. Other launches leave
the game as it is (and undo changes an interrupted session left behind):

- **Title** (`infinite_core::game_window`). The window is retitled "Hytale: Infinite" through
  `WM_SETTEXT`, the way any program can retitle another's window.
  Hytale's own title is compiled into `HytaleClient.exe`, so it can only change once the window
  exists. From the moment the game's process appears, its windows are looked for every 15 ms,
  including hidden ones SDL makes for it (but not SDL's own "SDL_app" helpers), and the rename is
  sent at once. The game applies it when it first handles its window messages, about 0.6 s after its
  window shows (measured with Hytale 0.7.7). The title is checked again every 100 ms.
- **Menu logo** (`infinite_core::menu_logo`). Hytale's home page and pause menu,
  `MainMenu/HomePage.ui` and `InGame/Overlays/MenuOverlay.ui` among the game's interface files, draw
  its logo as `Group #Logo` with a background image, and its menus can play sprite sheets (`Sprite`, as its loading spinner does). The game reads its interface files once,
  as it starts (it logs `Interface loaded.` a few seconds in). So the moment its process appears
  (checked every 100 ms, by which time the official launcher is done with the files), `#Logo` is
  shrunk to nothing, in case the game changes its picture at runtime, and a group of ours plays our
  sheet in its place. The sheet goes beside Hytale's own in `BigSpriteSheets`:
  `launcher/src-tauri/assets/menu-logo@2x.png`, 90 frames at 12 fps of the emblem with the airship
  flying round it (`launcher/src/assets/logo/orbit.webm`; the menus can't move anything, so the
  airship's flight is in the frames), made by `launcher/scripts/menu-logo-sheet.mjs`. The frame is
  placed so the emblem lines up with Hytale's logo and buttons; on the pause menu, where the logo
  heads a column of buttons, at the smaller size that menu gives Hytale's logo, with the column kept
  as long as before. Each changed page carries Hytale's original group, hex-encoded in a comment. So
  when the game exits, the pages are put back byte for byte and our image removed, and after a crash the same happens at the next start. Hytale started
  from the official launcher shows its own logo.
- **Mods tab note** (`infinite_core::mods_note`). The Mods tab of Hytale's world settings
  (`MainMenu/Adventure/WorldSettings.ui`, used both to create a world and to change one) gets two
  lines of our own under its list of mods: leave the boxes empty for every mod, or tick All mods
  and untick the ones to leave out, and a world keeps the player's choices (see *How launching
  works*). The lines go in at the same moment as the logo, whatever the logo setting, and are only
  ever added between two comments of ours (`infinite_core::ui_files::Patch`), so taking them out
  leaves the file byte for byte as it shipped.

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
    ├── world-mods.json            the mods set up in each world (see How launching works)
    ├── pack\                      copy of the installed pack.json and its branding images
    ├── UserData\                  linked into the game's UserData while this instance plays
    │   ├── Mods\                  mods that are ON, and the launcher's All mods row
    │   ├── Saves\                 worlds
    │   └── Configs\               configs
    └── disabled-mods\             mods that are OFF (moved out of Mods)
```

`HYTALE_INFINITE_DATA` in the environment names another folder to use instead, to try a launcher
out away from your own instances.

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
  for flows like *gameNotInstalled*, *missingMods* or *modsDontFit*.
- `state.rs`: shared state, a per-instance operation lock (operations on one instance never overlap),
  and progress events throttled to 10 per second.
- `watcher.rs`: the 2-second loop that tracks the session and the Hytale processes.
- `autoplay.rs` (Windows): drives the official launcher out of sight for one-click Play.
- `mod_fit.rs`: mods that aren't made for the installed Hytale (see *When Hytale updates*).
- `game_window.rs` (Windows): retitles the game's window, and builds our logo into its main and
  pause menus and our note into its Mods tab, while the official pack runs (see above).
- `world_mods.rs`: writes an instance's All mods row and sets its mods up in its worlds before the
  game starts, then in worlds made or changed while it runs (see *How launching works*).
- Events to the UI: `progress`, `launch-state`, `launch-again`, `processes`, `instances-changed`,
  `open-pack-file` (a `.infpack` opened while the app runs), `close-blocked`.
- Single instance: opening a `.infpack` while the app runs hands it to the open window.
- The program is called `infinite-launcher.exe`. As `hytale-infinite.exe` it was taken for the
  running game by the official launcher, which then wouldn't update Hytale.

## The UI (`launcher/src`)

- `lib/api.ts`: typed wrappers for every command and event. Outside Tauri (plain `pnpm dev` in a
  browser) it uses `lib/mock.ts`, an in-memory backend, so the UI can be worked on anywhere.
- `lib/store.tsx`: app state (instances, selected target, session, progress, toasts, open panel) and
  the pack's accent colours as CSS variables.
- `components/`: the home screen, laid out like the official launcher at 1024×640: logo, news cards,
  target picker, Play button, footer, and the animated background (`scene.ts`, procedural), which an
  airship tours every couple of minutes (`assets/airship/airship.webm`, drawn into the scene so it
  can pass in front of some islands and behind others). `AnimatedLogo.tsx` plays the emblem's intro
  once, then the airship flying round it over and over (the orbit the game's menus show too, which
  starts where the intro comes to rest; the intro fades into it), from the videos in
  `assets/logo/`, or a still image when the system asks for less motion. The pieces of the intro
  fly in a little smaller and lower, so they stay inside the window; once they're in, the emblem
  eases into place while it lights up, and the loop takes over as soon as the intro comes to rest.
  News cards and pack banners without pictures of their own get small pixel-art scenes in the
  background's style (`pixelArt.ts`, drawn by `CardArt.tsx`): the airship, an anvil, a pile of
  blocks, a telescope, or an island seeded by the pack.
- The look comes from the emblem (top of `App.css`): brass frames on deep teal, with the accent's
  cyan kept for what can be done (Play, toggles, progress, the tab you're on) and gold for links
  and updates. Framed things have cut corners instead of rounded ones, controls are solid rather
  than frosted, and titles are set in Lilita One.
- `lib/taskbar.ts`: the taskbar button's progress bar (downloads, launching), a flash when the
  player is needed, and a badge while Hytale runs.
- `panels/`: the mod manager (mods / CurseForge / instance settings), modpacks, export and settings.

## Testing

```sh
cargo test -p infinite-core      # pack format, installs/updates/export round trip, launch/restore, etc.
cargo clippy --workspace --all-targets
cd launcher && pnpm build         # type-check + bundle the UI
```
