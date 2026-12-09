import { useCallback, useEffect, useState } from "react";
import { Check, FileArchive, FolderCog, Hammer, Link as LinkIcon, Package, Play, RefreshCw, TriangleAlert } from "lucide-react";
import { api, assetUrl } from "../lib/api";
import { useLauncher } from "../lib/store";
import type { IndexResult, InstallOutcome, ManualDownload, PackIndexEntry, PackSourceArg } from "../lib/types";
import { CardArt } from "../components/CardArt";
import { hueColor } from "../components/pixelArt";
import { Avatar, EmptyState, Modal, ProgressLine, Spinner } from "../components/ui";
import { ReportSummary } from "./InstanceSettingsTab";
import { ManualDownloadsDialog } from "./ManualDownloads";
import { useOpQueue } from "./InstancePanel";

/** Browse pack indexes and install packs from an index, a file, a folder or a URL. */
export function PacksPanel({ file }: { file?: string }) {
  const { setPanel, instances, updates, progress, selectTarget, refreshInstances, refreshUpdates, reportError, toast, settings } = useLauncher();
  const [indexes, setIndexes] = useState<IndexResult[] | null>(null);
  const [installing, setInstalling] = useState<string | null>(null);
  const [outcome, setOutcome] = useState<InstallOutcome | null>(null);
  const [manual, setManual] = useState<{ id: string; items: ManualDownload[] } | null>(null);
  const [url, setUrl] = useState("");
  const [pendingFile, setPendingFile] = useState<string | undefined>(file);
  const queue = useOpQueue();

  useEffect(() => setPendingFile(file), [file]);

  const loadIndexes = useCallback(async () => {
    setIndexes(null);
    try {
      setIndexes(await api.listPackIndex());
    } catch (e) {
      reportError(e, "Couldn't load the pack list");
      setIndexes([]);
    }
  }, [reportError]);

  useEffect(() => {
    loadIndexes();
  }, [loadIndexes, settings?.packIndexes]);

  const install = async (key: string, source: PackSourceArg, sha256?: string | null) => {
    setInstalling(key);
    setOutcome(null);
    try {
      const result = await api.installPack(source, null, sha256);
      if (!result) return; // cancelled in the file picker
      setOutcome(result);
      setPendingFile(undefined);
      await refreshInstances();
      selectTarget(result.instance.id);
      refreshUpdates();
      if (result.report.manualDownloads.length) setManual({ id: result.instance.id, items: result.report.manualDownloads });
      toast({ kind: "success", title: `Installed ${result.instance.name}`, body: "It's selected: press Play when you're ready." });
    } catch (e) {
      reportError(e, "The pack couldn't be installed");
    } finally {
      setInstalling(null);
    }
  };

  const update = async (instanceId: string, entry: PackIndexEntry) => {
    setInstalling(entry.url);
    try {
      const report = await api.updatePack(instanceId, { kind: "url", url: entry.url }, entry.sha256);
      if (report) {
        toast({ kind: "success", title: `Updated to ${entry.version}` });
        if (report.manualDownloads.length) setManual({ id: instanceId, items: report.manualDownloads });
      }
      await Promise.all([refreshInstances(), refreshUpdates()]);
    } catch (e) {
      reportError(e, "The update failed");
    } finally {
      setInstalling(null);
    }
  };

  const buildArchive = async () => {
    try {
      const built = await api.buildPackArchive();
      if (built) {
        toast({
          kind: built.warnings.length ? "info" : "success",
          title: "Pack archive built",
          body: [built.path, ...built.warnings].join("\n"),
          sticky: built.warnings.length > 0,
        });
      }
    } catch (e) {
      reportError(e, "Couldn't build the pack");
    }
  };

  const installTask = progress["install"];
  const packs = (indexes ?? []).flatMap((ix) => ix.packs.map((p) => ({ ix, p })));
  const fileName = pendingFile?.split(/[\\/]/).pop();

  return (
    <Modal wide title="Modpacks" subtitle="Install a pack, or bring your own" icon={<Package size={20} />} onClose={() => setPanel(null)}>
      <div className="tab-body packs-panel">
        {pendingFile && (
          <div className="card card-accent row gap">
            <FileArchive size={22} />
            <div className="grow">
              <b>Install {fileName}?</b>
              <div className="dim small truncate">{pendingFile}</div>
            </div>
            <button className="btn" onClick={() => setPendingFile(undefined)}>
              Not now
            </button>
            <button className="btn btn-primary" disabled={installing !== null} onClick={() => install("file", { kind: "archive", path: pendingFile })}>
              {installing === "file" ? <Spinner size={14} /> : null} Install
            </button>
          </div>
        )}

        {installing && installTask && (
          <div className="card">
            <ProgressLine p={installTask} />
          </div>
        )}
        {outcome && (
          <div className="card card-ok">
            <div className="row gap">
              <Check size={18} />
              <b className="grow">
                {outcome.instance.name} {outcome.report.packVersion ?? ""} is installed
              </b>
              <button className="btn btn-primary btn-sm" onClick={() => setPanel(null)}>
                <Play size={14} /> Go play
              </button>
              <button className="btn btn-sm" onClick={() => setPanel({ kind: "instance", id: outcome.instance.id, tab: "mods" })}>
                Choose mods
              </button>
            </div>
            <ReportSummary report={outcome.report} />
          </div>
        )}

        <div className="section-head">
          <h3>Available packs</h3>
          <button className="icon-btn" onClick={loadIndexes} title="Refresh">
            <RefreshCw size={15} />
          </button>
        </div>
        {indexes === null ? (
          <div className="center-pad">
            <Spinner size={20} />
          </div>
        ) : packs.length === 0 ? (
          <EmptyState icon={<Package size={28} />} title="No packs listed">
            {(settings?.packIndexes.length ?? 0) === 0
              ? "Add a pack index URL in Settings, or install a pack from a file below."
              : "The pack lists couldn't be loaded. Check your connection, or install a pack from a file below."}
          </EmptyState>
        ) : (
          <div className="pack-grid">
            {packs.map(({ ix, p }) => {
              const inst = instances.find((i) => i.pack?.id === p.id);
              const upd = inst && updates.find((u) => u.instanceId === inst.id);
              const bg = assetUrl(p.background);
              const hue = [...p.id].reduce((h, c) => (h * 31 + c.charCodeAt(0)) % 360, 7);

              return (
                <div key={`${ix.url}:${p.id}`} className="pack-card">
                  {bg ? (
                    <div className="pack-bg" style={{ backgroundImage: `url("${bg}")` }} />
                  ) : (
                    // No banner of its own: an island of its own, in a colour of its own.
                    <div className="pack-bg">
                      <CardArt kind="island" seed={hue + 1} tint={hueColor(hue)} />
                    </div>
                  )}
                  <div className="pack-body">
                    <div className="row gap">
                      <Avatar src={p.icon} name={p.name} size={44} />
                      <div className="grow min0">
                        <div className="pack-name truncate">{p.name}</div>
                        <div className="dim small truncate">
                          {p.version}
                          {p.modCount ? ` · ${p.modCount} mods` : ""}
                          {p.authors.length ? ` · by ${p.authors.join(", ")}` : ""}
                        </div>
                      </div>
                    </div>
                    <div className="pack-summary">{p.summary}</div>
                    <div className="row gap wrap pack-tags">
                      {p.tags.slice(0, 4).map((t) => (
                        <span key={t} className="pill">
                          {t}
                        </span>
                      ))}
                    </div>
                    <div className="row gap pack-actions">
                      {p.website && (
                        <button className="btn btn-ghost btn-sm" onClick={() => api.openUrl(p.website!).catch(() => {})}>
                          Website
                        </button>
                      )}
                      <div className="grow" />
                      {inst ? (
                        upd ? (
                          <button className="btn btn-primary btn-sm" disabled={installing !== null} onClick={() => update(inst.id, p)}>
                            {installing === p.url ? <Spinner size={14} /> : null} Update to {p.version}
                          </button>
                        ) : (
                          <button
                            className="btn btn-sm"
                            onClick={() => {
                              selectTarget(inst.id);
                              setPanel(null);
                            }}
                          >
                            <Check size={14} /> Installed
                          </button>
                        )
                      ) : (
                        <button className="btn btn-primary btn-sm" disabled={installing !== null} onClick={() => install(p.url, { kind: "url", url: p.url }, p.sha256)}>
                          {installing === p.url ? <Spinner size={14} /> : null} Install
                        </button>
                      )}
                    </div>
                  </div>
                </div>
              );
            })}
          </div>
        )}
        {(indexes ?? [])
          .filter((ix) => ix.error)
          .map((ix) => (
            <div key={ix.url} className="banner banner-warn small">
              <TriangleAlert size={14} /> <span className="truncate">{ix.url}: {ix.error}</span>
            </div>
          ))}

        <div className="section-head">
          <h3>Install from elsewhere</h3>
        </div>
        <div className="card">
          <div className="row gap">
            <button className="btn" disabled={installing !== null} onClick={() => install("archive", { kind: "archive" })}>
              <FileArchive size={15} /> From a .infpack file…
            </button>
            <div className="search grow">
              <LinkIcon size={15} />
              <input value={url} onChange={(e) => setUrl(e.target.value)} placeholder="https://…/my-pack.infpack" spellCheck={false} />
            </div>
            <button
              className="btn"
              disabled={installing !== null || !/^https:\/\/\S+$/i.test(url.trim())}
              onClick={() => install("url", { kind: "url", url: url.trim() })}
            >
              {installing === "url" ? <Spinner size={14} /> : null} Install
            </button>
          </div>
        </div>

        <div className="section-head">
          <h3>For pack makers</h3>
        </div>
        <div className="card">
          <p className="dim small">
            A pack is a folder with a <code>pack.json</code> (see docs/PACK_FORMAT.md). Install it straight from the folder
            while you work on it (Re-sync picks up your changes), then build a <code>.infpack</code> to share.
          </p>
          <div className="row gap wrap">
            <button className="btn" disabled={installing !== null} onClick={() => install("folder", { kind: "folder" })}>
              <FolderCog size={15} /> Install from a pack folder…
            </button>
            <button className="btn" onClick={buildArchive}>
              <Hammer size={15} /> Build .infpack from a folder…
            </button>
          </div>
        </div>
      </div>
      {manual && (
        <ManualDownloadsDialog
          instanceId={manual.id}
          items={manual.items}
          queue={queue}
          onClose={() => {
            setManual(null);
            refreshInstances();
          }}
        />
      )}
    </Modal>
  );
}
