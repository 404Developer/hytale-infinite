import { useEffect, useState } from "react";
import { Share2 } from "lucide-react";
import { BRAND } from "../brand";
import { api } from "../lib/api";
import { useLauncher } from "../lib/store";
import { formatBytes, isHexColor, slugify } from "../lib/format";
import type { ExportOptions, InstanceDetail, UserDataEntry } from "../lib/types";
import { Field, Modal, Spinner, Toggle } from "../components/ui";

const ID_RE = /^[a-z0-9][a-z0-9._-]*$/;

/** Export an instance as a shareable `.infpack`. */
export function ExportPanel({ id }: { id: string }) {
  const { setPanel, reportError, toast } = useLauncher();
  const [detail, setDetail] = useState<InstanceDetail | null>(null);
  const [entries, setEntries] = useState<UserDataEntry[] | null>(null);
  const [opts, setOpts] = useState<ExportOptions | null>(null);
  const [authors, setAuthors] = useState("");
  const [exporting, setExporting] = useState(false);

  useEffect(() => {
    (async () => {
      try {
        const [d, e] = await Promise.all([api.getInstance(id), api.listUserDataEntries(id)]);
        setDetail(d);
        setEntries(e);
        setOpts({
          id: d.pack?.id ?? (slugify(d.name) || "my-pack"),
          name: d.pack?.name ?? d.name,
          version: d.pack?.version ?? "1.0.0",
          summary: d.summary ?? "",
          authors: [],
          links: { ...d.links },
          news: d.news,
          accent: d.branding.accent ?? BRAND.accent,
          accentAlt: d.branding.accentAlt ?? BRAND.accentAlt,
          includePaths: [],
          includeDisabled: true,
        });
      } catch (e) {
        reportError(e, "Couldn't prepare the export");
        setPanel(null);
      }
    })();
  }, [id, reportError, setPanel]);

  const back = () => setPanel({ kind: "instance", id, tab: "settings" });
  if (!detail || !opts || !entries) {
    return (
      <Modal title="Export as pack" icon={<Share2 size={20} />} onClose={back}>
        <div className="center-pad">
          <Spinner size={20} />
        </div>
      </Modal>
    );
  }

  const set = <K extends keyof ExportOptions>(k: K, v: ExportOptions[K]) => setOpts({ ...opts, [k]: v });
  const togglePath = (p: string) =>
    set("includePaths", opts.includePaths.includes(p) ? opts.includePaths.filter((x) => x !== p) : [...opts.includePaths, p]);
  const idOk = ID_RE.test(opts.id);
  const valid = idOk && opts.name.trim() && opts.version.trim();
  const includedSize = entries.filter((e) => opts.includePaths.includes(e.path)).reduce((n, e) => n + e.size, 0);
  const local = detail.mods.filter((m) => m.source.type === "local" && (m.enabled || opts.includeDisabled));

  const run = async () => {
    setExporting(true);
    try {
      const out = await api.exportPack(id, {
        ...opts,
        id: opts.id.trim(),
        name: opts.name.trim(),
        version: opts.version.trim(),
        authors: authors
          .split(",")
          .map((a) => a.trim())
          .filter(Boolean),
        news: opts.news?.trim() || null,
        accent: isHexColor(opts.accent) ? opts.accent : null,
        accentAlt: isHexColor(opts.accentAlt) ? opts.accentAlt : null,
      });
      if (out) {
        toast({ kind: "success", title: "Pack exported", body: out, sticky: true });
        back();
      }
    } catch (e) {
      reportError(e, "The export failed");
    } finally {
      setExporting(false);
    }
  };

  return (
    <Modal
      wide
      title="Export as pack"
      subtitle={`Share ${detail.name} as a .infpack anyone can install`}
      icon={<Share2 size={20} />}
      onClose={back}
      footer={
        <>
          <button className="btn" onClick={back}>
            Cancel
          </button>
          <button className="btn btn-primary" disabled={!valid || exporting} onClick={run}>
            {exporting ? <Spinner size={14} /> : <Share2 size={15} />} Export…
          </button>
        </>
      }
    >
      <div className="tab-body export-panel">
        <div className="grid-2">
          <Field label="Pack name">
            <input className="input" value={opts.name} onChange={(e) => set("name", e.target.value)} maxLength={64} />
          </Field>
          <Field label="Pack id" hint={idOk ? "Stays the same across versions, so updates find the pack." : "Lowercase letters, digits, - _ . only."}>
            <input className={`input ${idOk ? "" : "invalid"}`} value={opts.id} onChange={(e) => set("id", e.target.value.toLowerCase())} maxLength={48} spellCheck={false} />
          </Field>
          <Field label="Version">
            <input className="input" value={opts.version} onChange={(e) => set("version", e.target.value)} maxLength={32} spellCheck={false} />
          </Field>
          <Field label="Authors" hint="Comma separated">
            <input className="input" value={authors} onChange={(e) => setAuthors(e.target.value)} placeholder="You, your friends" />
          </Field>
        </div>
        <Field label="Summary">
          <input className="input" value={opts.summary} onChange={(e) => set("summary", e.target.value)} maxLength={200} placeholder="One line about the pack" />
        </Field>
        <div className="grid-2">
          <Field label="Website">
            <input className="input" value={opts.links.website ?? ""} onChange={(e) => set("links", { ...opts.links, website: e.target.value || null })} placeholder="https://" spellCheck={false} />
          </Field>
          <Field label="Discord invite">
            <input className="input" value={opts.links.discord ?? ""} onChange={(e) => set("links", { ...opts.links, discord: e.target.value || null })} placeholder="https://discord.gg/…" spellCheck={false} />
          </Field>
          <Field label="News feed" hint="Optional JSON feed shown on the home screen (docs/PACK_FORMAT.md)">
            <input className="input" value={opts.news ?? ""} onChange={(e) => set("news", e.target.value || null)} placeholder="https://…/news.json" spellCheck={false} />
          </Field>
          <Field label="Colours">
            <div className="row gap">
              <input type="color" className="color" value={isHexColor(opts.accent) ? opts.accent : BRAND.accent} onChange={(e) => set("accent", e.target.value)} />
              <input type="color" className="color" value={isHexColor(opts.accentAlt) ? opts.accentAlt : BRAND.accentAlt} onChange={(e) => set("accentAlt", e.target.value)} />
              <span className="dim small">Button and highlight colours</span>
            </div>
          </Field>
        </div>

        <div className="row gap toggle-row">
          <Toggle checked={opts.includeDisabled} onChange={(v) => set("includeDisabled", v)} />
          <div>
            <div>Include mods that are turned off</div>
            <div className="dim small">They're added as optional mods that start turned off.</div>
          </div>
        </div>

        <h3>Files to include</h3>
        <p className="dim small">
          Worlds, config folders and other files from this instance to ship with the pack. CurseForge mods are linked,
          not copied{local.length ? `; ${local.length} local mod file${local.length > 1 ? "s are" : " is"} bundled` : ""}.
        </p>
        <div className="check-list">
          {entries.length === 0 && <div className="dim small pad">Nothing to include yet. Play the instance once to create its files.</div>}
          {entries.map((e) => (
            <label key={e.path} className="check-item">
              <input type="checkbox" checked={opts.includePaths.includes(e.path)} onChange={() => togglePath(e.path)} />
              <span className="truncate grow">
                {e.path}
                {e.isDir ? "/" : ""}
              </span>
              <span className="dim small">{formatBytes(e.size)}</span>
            </label>
          ))}
        </div>
        {includedSize > 0 && <div className="dim small">Selected: {formatBytes(includedSize)}</div>}
      </div>
    </Modal>
  );
}
