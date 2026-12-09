import { useEffect, useState } from "react";
import { Eye, EyeOff, ExternalLink, FolderOpen, Settings as SettingsIcon } from "lucide-react";
import { BRAND } from "../brand";
import { api } from "../lib/api";
import { useLauncher } from "../lib/store";
import type { AfterLaunch, Settings } from "../lib/types";
import { Field, Modal, Spinner, Toggle } from "../components/ui";

const nullIfEmpty = (s: string | null | undefined) => (s && s.trim() ? s.trim() : null);

export function SettingsPanel() {
  const { settings, env, info, cfStatus, saveSettings, setPanel, reportError, toast } = useLauncher();
  const [draft, setDraft] = useState<Settings | null>(settings);
  const [indexes, setIndexes] = useState((settings?.packIndexes ?? []).join("\n"));
  const [showKey, setShowKey] = useState(false);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    if (!draft && settings) {
      setDraft(settings);
      setIndexes(settings.packIndexes.join("\n"));
    }
  }, [settings, draft]);

  if (!draft || !settings) {
    return (
      <Modal title="Settings" icon={<SettingsIcon size={20} />} onClose={() => setPanel(null)}>
        <div className="center-pad">
          <Spinner size={20} />
        </div>
      </Modal>
    );
  }

  const set = <K extends keyof Settings>(k: K, v: Settings[K]) => setDraft({ ...draft, [k]: v });
  const next: Settings = {
    ...draft,
    curseforgeApiKey: nullIfEmpty(draft.curseforgeApiKey),
    newsFeed: nullIfEmpty(draft.newsFeed),
    hytaleDataDir: nullIfEmpty(draft.hytaleDataDir),
    officialLauncherPath: nullIfEmpty(draft.officialLauncherPath),
    packIndexes: indexes
      .split(/\r?\n/)
      .map((s) => s.trim())
      .filter(Boolean),
    maxConcurrentDownloads: Math.min(16, Math.max(1, Math.round(draft.maxConcurrentDownloads) || 6)),
  };
  const dirty = JSON.stringify(next) !== JSON.stringify(settings);

  const save = async () => {
    setSaving(true);
    try {
      await saveSettings(next);
      toast({ kind: "success", title: "Settings saved" });
      setPanel(null);
    } catch (e) {
      reportError(e, "Couldn't save the settings");
    } finally {
      setSaving(false);
    }
  };

  const openFolder = (kind: "hytaleData" | "launcherData" | "vanillaUserData") =>
    api.openPath({ kind }).catch((e) => reportError(e, "Couldn't open the folder"));

  return (
    <Modal
      wide
      title="Settings"
      icon={<SettingsIcon size={20} />}
      onClose={() => setPanel(null)}
      footer={
        <>
          <button className="btn" onClick={() => setPanel(null)}>
            {dirty ? "Cancel" : "Close"}
          </button>
          <button className="btn btn-primary" disabled={!dirty || saving} onClick={save}>
            {saving ? <Spinner size={14} /> : null} Save
          </button>
        </>
      }
    >
      <div className="tab-body settings-panel">
        <section className="card">
          <h3>Hytale</h3>
          <div className="kv">
            <span>Game</span>
            <span>{env?.game ? `${env.game.version ?? "unknown version"} (${env.game.patchline})` : "Not installed yet"}</span>
            <span>Hytale Launcher</span>
            <span className="truncate" title={env?.launcherPath ?? ""}>
              {env?.launcherPath ?? "Not found"}
            </span>
            <span>Hytale folder</span>
            <span className="truncate" title={env?.dataDir}>
              {env?.dataDir}
            </span>
            <span>Your game data</span>
            <span className="truncate" title={env?.vanillaUserDataDir}>
              {env?.vanillaUserDataDir}
            </span>
          </div>
          <p className="dim small">
            Hytale is installed, updated and signed in to by the official Hytale Launcher. While you play a modpack, its
            mods and worlds stand in for your own, which come back when you quit. Your settings and keybinds stay the
            same everywhere.
          </p>
          <div className="row gap wrap">
            <button className="btn btn-sm" onClick={() => openFolder("hytaleData")}>
              <FolderOpen size={14} /> Hytale folder
            </button>
            <button className="btn btn-sm" onClick={() => openFolder("vanillaUserData")}>
              <FolderOpen size={14} /> Your game data
            </button>
            <button className="btn btn-sm" onClick={() => openFolder("launcherData")}>
              <FolderOpen size={14} /> Hytale: Infinite data
            </button>
          </div>
          <details className="advanced">
            <summary>Custom locations</summary>
            <Field label="Hytale folder" hint="Where the Hytale Launcher keeps the game (leave empty to detect)">
              <input className="input" value={draft.hytaleDataDir ?? ""} placeholder={env?.dataDir} onChange={(e) => set("hytaleDataDir", e.target.value)} spellCheck={false} />
            </Field>
            <Field label="Hytale Launcher program">
              <input
                className="input"
                value={draft.officialLauncherPath ?? ""}
                placeholder={env?.launcherPath ?? "hytale-launcher.exe"}
                onChange={(e) => set("officialLauncherPath", e.target.value)}
                spellCheck={false}
              />
            </Field>
          </details>
        </section>

        <section className="card">
          <h3>CurseForge</h3>
          <Field
            label="API key"
            hint={
              cfStatus?.source === "build" && !draft.curseforgeApiKey
                ? "This build includes a key. Add your own to use it instead."
                : "Needed to browse and download mods from CurseForge. Get a free key from the CurseForge console."
            }
          >
            <div className="row gap">
              <input
                className="input grow"
                type={showKey ? "text" : "password"}
                value={draft.curseforgeApiKey ?? ""}
                onChange={(e) => set("curseforgeApiKey", e.target.value)}
                placeholder={cfStatus?.source === "build" ? "Using the built-in key" : "Paste your key"}
                spellCheck={false}
                autoComplete="off"
              />
              <button className="icon-btn" onClick={() => setShowKey((s) => !s)} title={showKey ? "Hide" : "Show"}>
                {showKey ? <EyeOff size={16} /> : <Eye size={16} />}
              </button>
              <button className="btn btn-sm" onClick={() => api.openUrl(BRAND.curseforgeKeyHelpUrl).catch(() => {})}>
                <ExternalLink size={14} /> Get a key
              </button>
            </div>
          </Field>
          <div className="row gap toggle-row">
            <Toggle checked={draft.includePrereleaseFiles} onChange={(v) => set("includePrereleaseFiles", v)} />
            <span>Offer beta and alpha versions of mods</span>
          </div>
        </section>

        <section className="card">
          <h3>Modpacks</h3>
          <Field label="Pack lists" hint="One URL per line. Anyone can host a pack list (see docs/PACK_FORMAT.md).">
            <textarea className="input" rows={3} value={indexes} onChange={(e) => setIndexes(e.target.value)} spellCheck={false} />
          </Field>
          <Field label="News feed for unmodded Hytale" hint="Optional JSON feed for the home screen cards.">
            <input className="input" value={draft.newsFeed ?? ""} onChange={(e) => set("newsFeed", e.target.value)} placeholder="https://…/news.json" spellCheck={false} />
          </Field>
        </section>

        <section className="card">
          <h3>Launcher</h3>
          <Field label="While Hytale is running">
            <div className="segmented">
              {(
                [
                  ["keep-open", "Keep this window open"],
                  ["minimize", "Minimize this window"],
                ] as [AfterLaunch, string][]
              ).map(([v, label]) => (
                <button key={v} className={draft.afterLaunch === v ? "active" : ""} onClick={() => set("afterLaunch", v)}>
                  {label}
                </button>
              ))}
            </div>
          </Field>
          <Field label="Hytale's window">
            <div className="row gap toggle-row">
              <Toggle checked={draft.renameGameWindow} onChange={(v) => set("renameGameWindow", v)} />
              <span>Call it “{BRAND.name}”</span>
            </div>
            <div className="row gap toggle-row">
              <Toggle checked={draft.showMenuLogo} onChange={(v) => set("showMenuLogo", v)} />
              <span>Put the animated logo on its main menu</span>
            </div>
            <p className="dim small">
              Only while the {BRAND.name} pack plays, on Windows. The logo is added to your copy of Hytale as the pack
              starts, and taken out again when it closes. Plain Hytale and other packs keep Hytale's own look.
            </p>
          </Field>
          <Field label="Downloads at once">
            <input
              className="input narrow"
              type="number"
              min={1}
              max={16}
              value={draft.maxConcurrentDownloads}
              onChange={(e) => set("maxConcurrentDownloads", Number(e.target.value))}
            />
          </Field>
        </section>

        <section className="card">
          <h3>About</h3>
          <p>
            <b>{BRAND.name}</b> {info ? `v${info.version}` : ""}
          </p>
          <p className="dim small">
            {BRAND.disclaimer}. Hytale is a trademark of its owners. Hytale: Infinite doesn't download, change or share
            Hytale's game files and never sees your Hytale account. Mods come from their authors on CurseForge or from
            the packs you install.
          </p>
        </section>
      </div>
    </Modal>
  );
}
