# Pack format (v1)

Anyone can make a pack for Hytale: Infinite. A pack is a folder with a `pack.json`. To share it, zip
the folder into a `.infpack` file, or host the bare `pack.json` if the pack has no files of its own.

```text
my-pack/
├── pack.json        the manifest (required)
├── branding/        logo, background and icon (optional)
├── overrides/       files copied into the player's game data: configs, worlds, ... (optional)
└── mods/            mod files shipped inside the pack (optional, only for "file" sources)
```

The JSON Schema in [`schemas/pack-v1.schema.json`](schemas/pack-v1.schema.json) gives editors
autocomplete. Add `"$schema": "<path or URL to the schema>"` at the top of `pack.json`.

## `pack.json`

```json
{
  "formatVersion": 1,
  "id": "sky-islands",
  "name": "Sky Islands",
  "version": "1.3.0",
  "summary": "Start on a tiny island in the sky. Expand forever.",
  "authors": ["Cleo"],
  "links": {
    "website": "https://example.com/sky-islands",
    "discord": "https://discord.gg/example"
  },
  "news": "https://example.com/sky-islands/news.json",
  "branding": {
    "logo": "branding/logo.png",
    "background": "branding/background.jpg",
    "icon": "branding/icon.png",
    "accent": "#3fd29a",
    "accentAlt": "#ffd36b"
  },
  "game": { "patchline": "release" },
  "mods": [
    {
      "id": "island-core",
      "name": "Island Core",
      "category": "Core",
      "source": { "type": "curseforge", "projectId": 123456, "fileId": 7654321 }
    },
    {
      "id": "minimap",
      "category": "Quality of Life",
      "required": false,
      "enabledByDefault": false,
      "source": { "type": "curseforge", "projectId": 234567, "fileId": 8765432 }
    },
    {
      "id": "island-quests",
      "category": "Progression",
      "source": { "type": "file", "path": "mods/island-quests-1.0.0.jar" },
      "hashes": { "sha1": "0123456789abcdef0123456789abcdef01234567" }
    }
  ]
}
```

| Field | Required | Meaning |
| --- | --- | --- |
| `formatVersion` | yes | Always `1` for this version of the format. |
| `id` | yes | Stable id, 2–64 characters of `a-z 0-9 - _ .`. **Never change it**: updates find the installed pack by id. |
| `name` | yes | Display name. |
| `version` | yes | Use [semver](https://semver.org) (`1.4.0`). Updates are offered when the pack list has a newer version. |
| `summary` | | One line shown in lists and on the home screen. |
| `description`, `authors`, `license` | | Shown to players. |
| `links` | | `website`, `discord`, `source`, `issues`. Website and Discord get buttons on the home screen. |
| `news` | | `https://` URL of a [news feed](#news-feed) shown while the pack is selected. |
| `branding` | | See [Branding](#branding). |
| `game.patchline` | | Hytale patchline the pack is made for (`release`). Informational. |
| `game.minVersion` | | Oldest Hytale version the pack supports. Informational. |
| `mods` | | The mod list. See [Mods](#mods). |
| `overrides` | | Folder copied into the player's game data. Default `overrides`. |

## Mods

Every mod has an `id` that is unique within the pack and **stays the same across pack versions**: the
launcher uses it to keep each player's on/off choices when they update.

Players don't tick a pack's mods in Hytale's world settings: a new world gets every mod that is on
in the instance, and a mod added later comes on in every world. To leave a few out of a new world,
they tick the **All mods** row the launcher adds to the list, then untick those. A player can still
turn a mod off in one world's settings, and it stays off there. Turning a mod off in the launcher
turns it off in every world.

| Field | Default | Meaning |
| --- | --- | --- |
| `id` | | Stable id, same rules as the pack id. |
| `name`, `description`, `category` | from the mod | Shown in the mod list. Mods are grouped by `category`. |
| `required` | `true` | Required mods can't be turned off. |
| `enabledByDefault` | `true` | For optional mods (`"required": false`): on or off after the first install. |
| `source` | | Where the file comes from (below). |
| `hashes` | | `sha1` and/or `sha256` of the file. Required for `url` sources, recommended for all. |
| `size` | | File size in bytes (shown before downloading). |

### Sources

**`curseforge`**: `{ "type": "curseforge", "projectId": 123456, "fileId": 7654321 }`

The launcher downloads the exact file from CurseForge, so authors get their download counts and you
never re-upload other people's work. Find the ids on the mod's CurseForge page (project id in the
sidebar, file id in the file's URL). Some authors don't allow other apps to download their files; for
those, players are asked to download the file from the CurseForge website, and the launcher picks it
up from their Downloads folder.

**`url`**: `{ "type": "url", "url": "https://…/my-mod-1.2.0.jar", "fileName": "my-mod-1.2.0.jar" }`

A direct download. Must be `https://` and must declare `hashes`. Only use this for files you're
allowed to share from that address.

**`file`**: `{ "type": "file", "path": "mods/my-mod-1.0.0.jar" }`

A file inside the pack, for your own mods or mods whose licence allows bundling. Only works in
`.infpack` archives and pack folders, not in a bare hosted `pack.json`.

Every download is checked against the declared hashes (and CurseForge's own hashes) before it is
installed.

## Overrides

Everything inside `overrides/` is copied into the instance's game data (the folder Hytale calls
`UserData`): mod configs, server settings, a starter world in `Saves/`, and so on.

On updates the launcher refreshes override files **unless the player changed them**: it remembers a
hash of every file it wrote, and if the file on disk no longer matches, the player's version is kept
(and listed in the update report). New files are always added.

Don't put mod files in `overrides/Mods`: list them in `mods` so players can turn them on and off.

## Branding

| Field | Size | Used for |
| --- | --- | --- |
| `logo` | about 600×280, transparent PNG | Replaces the logo top-left. |
| `background` | 2048×1280 (16:10) | Replaces the animated background. Keep the left side calm: the news cards and buttons sit there. |
| `icon` | 256×256 | Lists and pickers. |
| `accent`, `accentAlt` | `#rrggbb` | `accent`: the Play button, toggles, progress bars, the tab you're on, and the aurora and crystals in the art. `accentAlt`: links, update markers and focus rings. The launcher's brass frames stay as they are. |

Images are relative paths inside the pack (`branding/logo.png`) or `https://` URLs. In a bare hosted
`pack.json`, relative paths are resolved next to the `pack.json` URL.

## Sharing a pack

### `.infpack` archives

A `.infpack` is a zip of the pack folder (`pack.json` at the root, or inside one top-level folder).
Build one from the launcher (**Library → Browse modpacks → Build .infpack from a folder**) or with the
command-line tool:

```sh
cargo run -p infinite-pack -- validate path/to/my-pack
cargo run -p infinite-pack -- build path/to/my-pack            # writes my-pack-<version>.infpack
cargo run -p infinite-pack -- index-entry my-pack-1.3.0.infpack --url https://…/my-pack-1.3.0.infpack
```

Players install it with **Library → Browse modpacks → From a .infpack file**, by double-clicking it
(the installer registers the file type), or from a pack list.

Any instance can also be exported as a pack: **gear button → Instance → Export as pack**.

### Developing a pack

**Install from a pack folder** links an instance to your working folder. After editing `pack.json`
or the overrides, press **Re-sync from folder** in the instance settings to apply the changes, then
play-test.

### Pack lists (indexes)

A pack list is a JSON file anyone can host (a GitHub repository works well). Players add its URL in
**Settings → Modpacks**. The launcher shows the packs, installs them, and offers updates when the
`version` goes up.

```json
{
  "formatVersion": 1,
  "name": "My packs",
  "packs": [
    {
      "id": "sky-islands",
      "name": "Sky Islands",
      "summary": "Start on a tiny island in the sky. Expand forever.",
      "authors": ["Cleo"],
      "icon": "https://example.com/sky-islands/icon.png",
      "background": "https://example.com/sky-islands/banner.jpg",
      "tags": ["skyblock"],
      "version": "1.3.0",
      "url": "https://example.com/sky-islands/sky-islands-1.3.0.infpack",
      "sha256": "…",
      "website": "https://example.com/sky-islands",
      "modCount": 58
    }
  ]
}
```

`url`, `icon` and `background` may be relative to the index file. `url` points at a `.infpack` or a
bare `pack.json`. Include `sha256` (from `infinite-pack index-entry`) so the download is verified.
The `id` must match the `id` inside the pack.

### When Hytale updates

Each mod's own `manifest.json` says which versions of Hytale it's made for (`ServerVersion`). When
Hytale moves on from some of a pack's mods, the launcher looks in the pack lists before it starts
the game, and installs a newer version of the pack without asking. If there isn't one, the player
chooses whether to play without those mods. So after a Hytale update, publish a version with
updated mods as soon as you can.

## News feed

The home screen shows the first two items of the selected pack's feed (or of the feed set in Settings
for unmodded Hytale). **View All** lists up to 12.

```json
{
  "items": [
    {
      "title": "Update 1.3: The Deep",
      "summary": "New cave biomes, a mining questline and 12 new mods.",
      "image": "https://example.com/news/1.3.jpg",
      "url": "https://example.com/news/1.3",
      "date": "2026-12-01"
    }
  ]
}
```

A bare array of items works too. `image` and `url` may be relative to the feed. Images look best at
606×320 (shown at 303×160). Feeds must be served over `https://`.

## Rules the launcher enforces

- Paths can't escape the pack (`..`, absolute paths and symlinks are rejected), in `pack.json` and in
  archives.
- Archives are limited to 50,000 entries and 4 GB unpacked.
- `url` mod sources must be `https://` and carry a hash; every download is hash-checked.
- A pack can't use the `local` source type (that's only for mods players add themselves).
- `formatVersion` newer than the launcher understands is refused with a message to update.
