import { useEffect, useMemo, useState, type Dispatch, type SetStateAction } from "react";
import { Check, Download, ExternalLink, FilePlus2, FolderInput, Lock, Search, Trash2, TriangleAlert, Upload } from "lucide-react";
import { api, onFileDrop } from "../lib/api";
import { useLauncher } from "../lib/store";
import { formatBytes, isUrl } from "../lib/format";
import { misfitReason, misfitTitle } from "../lib/modFit";
import type { InstanceDetail, ManualDownload, Misfit, ModFit, ModView, PlayMisfits } from "../lib/types";
import { Avatar, ConfirmButton, EmptyState, Spinner, Toggle } from "../components/ui";

type Filter = "all" | "enabled" | "disabled" | "user";

export function ModsTab({
  detail,
  setDetail,
  reload,
  queue,
  onBrowse,
  onManual,
}: {
  detail: InstanceDetail;
  setDetail: Dispatch<SetStateAction<InstanceDetail | null>>;
  reload: () => Promise<void>;
  queue: <R>(fn: () => Promise<R>) => Promise<R>;
  onBrowse: () => void;
  onManual: (items: ManualDownload[]) => void;
}) {
  const { reportError, toast, playMisfits } = useLauncher();
  const [query, setQuery] = useState("");
  const [filter, setFilter] = useState<Filter>("all");
  const [dropping, setDropping] = useState(false);
  const [adding, setAdding] = useState(false);
  const [fit, setFit] = useState<ModFit | null>(null);
  const locked = detail.playing;
  const id = detail.id;

  // Queued, so it sees the change that's being made to a mod.
  useEffect(() => {
    let stale = false;
    queue(() => api.getModFit(id)).then(
      (f) => !stale && setFit(f),
      () => !stale && setFit(null),
    );
    return () => {
      stale = true;
    };
  }, [id, detail.mods, queue]);

  const choose = (play: PlayMisfits) => {
    queue(() => playMisfits(id, play))
      .then(setFit)
      .catch((e) => reportError(e));
  };

  const setEnabled = (keys: string[], enabled: boolean) => {
    if (keys.length === 0) return;
    const set = new Set(keys);
    setDetail((d) =>
      d
        ? {
            ...d,
            mods: d.mods.map((m) => (set.has(m.key) && !(m.required && !enabled) ? { ...m, enabled } : m)),
            enabledModCount: d.mods.filter((m) => (set.has(m.key) && !(m.required && !enabled) ? enabled : m.enabled)).length,
          }
        : d,
    );
    queue(() => (keys.length === 1 ? api.setModEnabled(id, keys[0], enabled) : api.setModsEnabled(id, keys, enabled))).catch(
      (e) => {
        reportError(e, "Couldn't change the mod");
        reload();
      },
    );
  };

  const remove = (m: ModView) => {
    queue(() => api.removeMod(id, m.key))
      .then(() => {
        toast({ kind: "success", title: `Removed ${m.name}` });
        return reload();
      })
      .catch((e) => reportError(e, `Couldn't remove ${m.name}`));
  };

  const addFiles = async (paths?: string[]) => {
    setAdding(true);
    try {
      const added = await queue(() => api.addLocalMods(id, paths));
      if (added.length > 0) {
        toast({
          kind: "success",
          title: `Added ${added.length} mod${added.length > 1 ? "s" : ""}`,
          body: added.map((m) => m.name).join(", "),
        });
      } else if (paths && paths.length > 0) {
        toast({ kind: "info", title: "No mods found", body: "Drop Hytale mod files (.jar or .zip) or mod folders." });
      }
      await reload();
    } catch (e) {
      reportError(e, "Couldn't add the mods");
    } finally {
      setAdding(false);
    }
  };

  // Drag and drop mod files onto the window.
  const addRef = useLatest(addFiles);
  useEffect(() => onFileDrop((paths) => !locked && addRef.current(paths), (h) => setDropping(h && !locked)), [locked, addRef]);

  const missing = detail.mods.filter((m) => !m.present);
  const q = query.trim().toLowerCase();
  const visible = detail.mods.filter((m) => {
    if (q && !`${m.name} ${m.description ?? ""} ${m.category ?? ""} ${m.fileName}`.toLowerCase().includes(q)) return false;
    if (filter === "enabled") return m.enabled;
    if (filter === "disabled") return !m.enabled;
    if (filter === "user") return m.origin === "user";
    return true;
  });

  const groups = useMemo(() => {
    const map = new Map<string, ModView[]>();
    for (const m of visible) {
      const g = m.origin === "user" ? "Added by you" : (m.category ?? (detail.pack ? "Pack mods" : "Mods"));
      if (!map.has(g)) map.set(g, []);
      map.get(g)!.push(m);
    }
    // "Added by you" always last.
    const user = map.get("Added by you");
    if (user) {
      map.delete("Added by you");
      map.set("Added by you", user);
    }
    return [...map.entries()];
  }, [visible, detail.pack]);

  if (detail.mods.length === 0) {
    return (
      <div className={`tab-body ${dropping ? "dropping" : ""}`}>
        <EmptyState icon={<FilePlus2 size={30} />} title="No mods yet">
          Add mods from CurseForge, or drop mod files (.jar / .zip) here.
          <div className="row gap center mt">
            <button className="btn btn-primary" onClick={onBrowse}>
              <Search size={15} /> Browse CurseForge
            </button>
            <button className="btn" onClick={() => addFiles()} disabled={adding || locked}>
              {adding ? <Spinner size={14} /> : <Upload size={15} />} Add files
            </button>
          </div>
        </EmptyState>
        {dropping && <DropHint />}
      </div>
    );
  }

  return (
    <div className={`tab-body mods-tab ${dropping ? "dropping" : ""}`}>
      <div className="toolbar">
        <div className="search">
          <Search size={15} />
          <input value={query} onChange={(e) => setQuery(e.target.value)} placeholder="Filter mods" spellCheck={false} />
        </div>
        <div className="segmented">
          {(
            [
              ["all", "All"],
              ["enabled", "On"],
              ["disabled", "Off"],
              ["user", "Yours"],
            ] as [Filter, string][]
          ).map(([f, label]) => (
            <button key={f} className={filter === f ? "active" : ""} onClick={() => setFilter(f)}>
              {label}
            </button>
          ))}
        </div>
        <div className="toolbar-spacer" />
        <button className="btn btn-sm" onClick={() => addFiles()} disabled={adding || locked} title="Add mod files from your computer (or drag them here)">
          {adding ? <Spinner size={14} /> : <Upload size={14} />} Add files
        </button>
      </div>

      {locked && (
        <div className="banner">
          <Lock size={15} /> You're playing this instance. Mods can be changed again after you quit Hytale.
        </div>
      )}
      {fit && fit.misfits.length > 0 && (
        <div className="banner banner-warn">
          <TriangleAlert size={15} />
          <span>
            {misfitTitle(fit)} for Hytale {fit.game}.
            {fit.play === "without" && " You're playing without them."}
            {fit.play === "with" && " You're playing with them anyway."}
          </span>
          {!locked && (
            <button className="linkish accent" onClick={() => choose(fit.play === "without" ? "with" : "without")}>
              {fit.play === "without" ? "Play with them" : "Play without them"}
            </button>
          )}
        </div>
      )}
      {missing.length > 0 && (
        <div className="banner banner-warn">
          <TriangleAlert size={15} />
          <span>
            {missing.length} mod{missing.length > 1 ? "s need" : " needs"} to be downloaded by hand.
          </span>
          <button
            className="linkish accent"
            onClick={() =>
              onManual(
                missing.map((m) => ({
                  modKey: m.key,
                  name: m.name,
                  fileName: m.fileName,
                  pageUrl: isUrl(m.website) ? m.website : "https://www.curseforge.com/hytale",
                })),
              )
            }
          >
            <Download size={13} /> Show me
          </button>
          <button
            className="linkish"
            onClick={() =>
              queue(() => api.importManualDownloads(id))
                .then((found) => {
                  toast(
                    found.length
                      ? { kind: "success", title: `Imported ${found.length} mod${found.length > 1 ? "s" : ""}`, body: found.join(", ") }
                      : { kind: "info", title: "Nothing found in Downloads yet" },
                  );
                  return reload();
                })
                .catch((e) => reportError(e))
            }
          >
            <FolderInput size={13} /> Import from Downloads
          </button>
        </div>
      )}

      <div className="mod-list">
        {groups.length === 0 && <div className="dim pad">No mods match.</div>}
        {groups.map(([group, mods]) => {
          const optional = mods.filter((m) => !m.required);
          const allOn = optional.every((m) => m.enabled);
          return (
            <div key={group} className="mod-group">
              <div className="mod-group-head">
                <span className="mod-group-name">{group}</span>
                <span className="dim">
                  {mods.filter((m) => m.enabled).length}/{mods.length}
                </span>
                <div className="toolbar-spacer" />
                {optional.length > 1 && !locked && (
                  <button
                    className="linkish"
                    onClick={() =>
                      setEnabled(
                        optional.filter((m) => m.enabled === allOn).map((m) => m.key),
                        !allOn,
                      )
                    }
                  >
                    {allOn ? "Turn all off" : "Turn all on"}
                  </button>
                )}
              </div>
              {mods.map((m) => (
                <ModRow
                  key={m.key}
                  m={m}
                  misfit={m.enabled ? fit?.misfits.find((x) => x.key === m.key) : undefined}
                  locked={locked}
                  onToggle={(v) => setEnabled([m.key], v)}
                  onRemove={() => remove(m)}
                />
              ))}
            </div>
          );
        })}
      </div>
      {dropping && <DropHint />}
    </div>
  );
}

function ModRow({
  m,
  misfit,
  locked,
  onToggle,
  onRemove,
}: {
  m: ModView;
  misfit?: Misfit;
  locked: boolean;
  onToggle: (v: boolean) => void;
  onRemove: () => void;
}) {
  const toggleTitle = m.required ? "Required by the pack" : m.enabled ? "Turn off" : "Turn on";
  return (
    <div className={`mod-row ${m.enabled ? "" : "off"} ${m.present ? "" : "missing"}`}>
      <Avatar src={m.iconUrl} name={m.name} size={36} />
      <div className="mod-main">
        <div className="mod-name">
          <span className="truncate">{m.name}</span>
          {m.version && <span className="mod-version">{m.version}</span>}
          {isUrl(m.website) && (
            <button className="icon-btn tiny" title="Open mod page" onClick={() => api.openUrl(m.website!).catch(() => {})}>
              <ExternalLink size={12} />
            </button>
          )}
        </div>
        <div className="mod-desc truncate" title={m.description ?? m.fileName}>
          {m.description || m.fileName}
          {m.size ? <span className="dim"> · {formatBytes(m.size)}</span> : null}
        </div>
      </div>
      <div className="mod-badges">
        {m.required && (
          <span className="pill" title="The pack needs this mod">
            <Lock size={10} /> Required
          </span>
        )}
        {m.source.type === "curseforge" && <span className="pill pill-cf">CurseForge</span>}
        {m.source.type === "local" && <span className="pill">Local file</span>}
        {!m.present && <span className="pill pill-warn">Missing</span>}
        {misfit && <span className="pill pill-warn">{misfitReason(misfit)}</span>}
      </div>
      <div className="mod-actions">
        {m.origin === "user" && (
          <ConfirmButton className="icon-btn danger" confirmLabel={<Check size={15} />} onConfirm={onRemove} disabled={locked}>
            <Trash2 size={15} />
          </ConfirmButton>
        )}
        <Toggle checked={m.enabled} onChange={onToggle} disabled={locked || m.required} title={toggleTitle} />
      </div>
    </div>
  );
}

function DropHint() {
  return (
    <div className="drop-hint">
      <Upload size={28} />
      <div>Drop mod files to add them</div>
    </div>
  );
}

function useLatest<T>(value: T) {
  const [ref] = useState(() => ({ current: value }));
  ref.current = value;
  return ref;
}
