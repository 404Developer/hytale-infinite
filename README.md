# Hytale: Infinite

A launcher for Hytale modpacks, and the home of **Hytale: Infinite**, a big kitchen-sink modpack for
Hytale.

> **Unofficial.** Hytale: Infinite is a fan project. It is not made, endorsed or supported by Hypixel
> Studios. Hytale is a trademark of its owners.

![The Hytale: Infinite launcher](docs/images/launcher.png)

## What it does

- **Play Hytale or any modpack** from a launcher laid out like the official one. Each pack gets its own
  mods, worlds and settings, so packs never mix with each other or with your unmodded game.
- **Pick your mods.** Turn any optional mod in a pack on or off. Required mods stay on.
- **Add mods from CurseForge** (search, categories, required dependencies included) or from files on
  your computer, by button or drag and drop.
- **Install packs** from pack lists, `.infpack` files (double-click works), links or folders. Updates
  keep your on/off choices, the mods you added and any configs you edited.
- **Make packs.** Export any instance as a `.infpack`, or write a `pack.json` by hand. Anyone can host
  a pack list. See [the pack format](docs/PACK_FORMAT.md).

## How it works with Hytale

Hytale's EULA allows the game to be installed and signed in to **only through the official Hytale
Launcher**. So Hytale: Infinite never downloads game files and never touches your account. It uses
the official launcher for you instead. When you press **Play**:

1. For a modpack, the pack's mods, worlds and configs take the place of your own. Yours are moved
   aside, never copied or deleted, and your settings and keybinds stay the same. New worlds start
   with all of the pack's mods on, so there's nothing to tick in Hytale. To leave some out while
   creating a world, tick **All mods** on its Mods tab, then untick them. Later, untick a mod in a
   world's settings to turn it off there; it stays off.
2. The official launcher starts out of sight and Hytale: Infinite presses **Play** in it. If it needs
   you, to sign in for example, it comes on screen, and Play is still pressed for you afterwards.
3. Once the game is running the official launcher closes. When you quit, your own mods and worlds are
   put back.

A Hytale update can break mods made for the version before it. Hytale: Infinite checks before it
starts the game: it gets the pack's newest version, and if some mods still aren't ready for the new
Hytale, it asks whether to play without them for now. What you've built with them stays in your
worlds, and works again once they're updated.

While the Hytale: Infinite pack plays, the game's window is called "Hytale: Infinite", its main
menu plays the animated Hytale: Infinite logo in place of Hytale's, and the Mods tab of its world
settings has a note saying how the pack's mods are switched on. These are added to your copy of the
game as the pack starts and taken out again when it closes: two layout files change and our own
image and text are added, and nothing of Hytale's is shipped. Plain Hytale and other packs keep
Hytale's own look. The title and the logo can be turned off in **Library → Settings → Launcher**. The launcher's taskbar button
shows download and launch progress, and a badge while Hytale runs.

See [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) for the details.

## Getting started

You need Windows 10 or 11 with [Hytale](https://hytale.com) installed through the official Hytale
Launcher.

Browsing CurseForge needs a CurseForge API key. Get a free key from the
[CurseForge console](https://console.curseforge.com/) and paste it into **Library → Settings →
CurseForge**. Release builds can include a key (see below).

## Building from source

Requirements: [Rust](https://rustup.rs) 1.95+, [Node.js](https://nodejs.org) 22+,
[pnpm](https://pnpm.io) and WebView2 (built into Windows 11).

```sh
cd launcher
pnpm install
pnpm tauri dev        # run the launcher with hot reload
pnpm tauri build      # build the installer (launcher/src-tauri/target/release/bundle/nsis)
```

To include a CurseForge API key in a build, set `INFINITE_CURSEFORGE_API_KEY` when building. A key a
player enters in Settings always wins.

Working on the UI only? `pnpm dev` in `launcher/` serves it at http://localhost:1420 with a mock
backend, so it runs in any browser.

Tests and checks:

```sh
cargo test --workspace
cargo clippy --workspace --all-targets
cd launcher && pnpm build
```

## Repository layout

| Path | What |
| --- | --- |
| `crates/infinite-core` | Launcher logic: packs, instances, CurseForge, downloads, launching |
| `crates/infinite-pack` | CLI for pack makers: `validate`, `build`, `index-entry` |
| `launcher/` | The desktop app (Tauri 2 + React) |
| `packs/hytale-infinite` | The Hytale: Infinite pack |
| `pack-index/index.json` | The official pack list (the launcher's default) |
| `news/news.json` | News shown when Hytale: Infinite is selected |
| `docs/` | [Architecture](docs/ARCHITECTURE.md), [pack format](docs/PACK_FORMAT.md), [roadmap](docs/ROADMAP.md) |

## Status

Early. The launcher works end to end; the pack's mod list is next. See the
[roadmap](docs/ROADMAP.md).
