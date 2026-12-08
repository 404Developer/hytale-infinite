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

- **No game files.** We never download, patch, copy or redistribute Hytale. Installing and updating
  the game happens in the official launcher.
- **No accounts.** We never see, store or forward Hytale credentials or tokens, and there is no
  offline mode. Sign-in happens in the official launcher.
- **Own branding.** The layout follows the official launcher so it feels familiar, but the logo, art,
  icon and colours are original, and the UI always says it's unofficial.
- **Mods come from their authors.** Packs reference CurseForge files by id; the launcher downloads them
  through the CurseForge API and respects authors who opt out of third-party downloads.

## How launching works

The official launcher stores its settings in `%APPDATA%\Hytale\patchline.json`, including
`user_data`: the folder the game uses for mods, worlds and settings. Every instance gets its own
`UserData` folder, and launching an instance means pointing the official launcher at it for one play
session:

1. **Check.** The game must not be running. If `user_data` has to change, the official launcher must be
   closed too (it reads the file at start-up and may write it on exit).
2. **Switch.** Back up `patchline.json` to `state/patchline.json.bak`, then atomically rewrite
   `user_data` (all other keys are preserved). Write `state/launch-session.json` with the previous and
   new values.
3. **Hand off.** Start `hytale-launcher.exe`. The player signs in if needed and presses **Play**
   there.
4. **Watch.** Every 2 seconds the app checks whether `hytale-launcher` and `HytaleClient` are running
   and shows *Waiting for Play* / *Playing*. The window can't be closed meanwhile (it minimizes).
5. **Restore.** When both have exited (after a 20-second grace period for the launcher to start, and
   3 quiet polls), `user_data` is set back, but only if it still holds our value. If someone changed it
   meanwhile, it's left alone.
6. **Recover.** If the app crashes or the PC restarts mid-session, the session file is found at the
   next start and the restore runs then.

Unmodded Hytale is a launch target too: it points the official launcher back at the player's normal
`UserData` folder (the one that was configured before Hytale: Infinite ever changed it).

## Data on disk

```text
%APPDATA%\HytaleInfinite\
├── settings.json
├── state\
│   ├── launch-session.json        the running session (crash recovery)
│   └── patchline.json.bak         backup of the official launcher's settings
├── cache\
│   ├── files\<sha1|sha256>        content-addressed download cache, shared by all instances
│   └── tmp\                       staging for pack installs
└── instances\<id>\
    ├── instance.json              mod list, on/off state, pack version, override hashes
    ├── pack\                      copy of the installed pack.json and its branding images
    ├── UserData\                  the game data folder for this instance
    │   └── Mods\                  mods that are ON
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
  for flows like *officialLauncherRunning* or *missingMods*.
- `state.rs`: shared state, a per-instance operation lock (operations on one instance never overlap),
  and progress events throttled to 10 per second.
- `watcher.rs`: the 2-second loop that tracks the session and the Hytale processes.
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
- `panels/`: the mod manager (mods / CurseForge / instance settings), modpacks, export and settings.

## Testing

```sh
cargo test -p infinite-core      # pack format, installs/updates/export round trip, launch/restore, etc.
cargo clippy --workspace --all-targets
cd launcher && pnpm build         # type-check + bundle the UI
```
