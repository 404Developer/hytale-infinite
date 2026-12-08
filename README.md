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
Launcher**. So Hytale: Infinite never downloads game files and never touches your account. When you
press **Play**:

1. It points the official launcher at the pack's own game data folder.
2. It opens the official launcher, where you press **Play** (and sign in, if asked).
3. When you quit, it points the official launcher back at your normal game data.

That's why playing a pack takes one extra click in the official launcher. See
[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) for the details.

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
