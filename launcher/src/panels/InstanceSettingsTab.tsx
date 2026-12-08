import { useState } from "react";
import { ArrowUpCircle, FileArchive, FolderOpen, PackageOpen, RefreshCw, Save, Share2, Trash2 } from "lucide-react";
import { api } from "../lib/api";
import { useLauncher } from "../lib/store";
import { timeAgo } from "../lib/format";
import type { InstallReport, InstanceDetail, ManualDownload, PackOrigin, PackSourceArg } from "../lib/types";
import { ConfirmButton, Spinner } from "../components/ui";

export function InstanceSettingsTab({
  detail,
  reload,
  queue,
  onManual,
}: {
  detail: InstanceDetail;
  reload: () => Promise<void>;
  queue: <R>(fn: () => Promise<R>) => Promise<R>;
  onManual: (items: ManualDownload[]) => void;
}) {
  const { updates, refreshUpdates, refreshInstances, setPanel, reportError, toast, progress } = useLauncher();
  const [name, setName] = useState(detail.name);
  const [saving, setSaving] = useState(false);
  const [updating, setUpdating] = useState(false);
  const [checking, setChecking] = useState(false);
  const [report, setReport] = useState<InstallReport | null>(null);
  const update = updates.find((u) => u.instanceId === detail.id);
  const pack = detail.pack;
  const task = progress[`update:${detail.id}`];
  const locked = detail.playing;

  const rename = async () => {
    setSaving(true);
    try {
      await queue(() => api.renameInstance(detail.id, name));
      await Promise.all([reload(), refreshInstances()]);
      toast({ kind: "success", title: "Renamed" });
    } catch (e) {
      reportError(e, "Couldn't rename the instance");
    } finally {
      setSaving(false);
    }
  };

  const runUpdate = async (source?: PackSourceArg, sha256?: string | null) => {
    setUpdating(true);
    setReport(null);
    try {
      const r = await queue(() => api.updatePack(detail.id, source, sha256));
      if (!r) return; // picker cancelled
      setReport(r);
      if (r.manualDownloads.length) onManual(r.manualDownloads);
      toast({ kind: "success", title: r.packVersion ? `Updated to ${r.packVersion}` : "Pack updated" });
      await Promise.all([reload(), refreshInstances(), refreshUpdates()]);
    } catch (e) {
      reportError(e, "The update failed");
    } finally {
      setUpdating(false);
    }
  };

  const check = async () => {
    setChecking(true);
    await refreshUpdates();
    setChecking(false);
  };

  const remove = async () => {
    try {
      await queue(() => api.deleteInstance(detail.id));
      toast({ kind: "success", title: `Deleted ${detail.name}` });
      setPanel(null);
      refreshInstances();
    } catch (e) {
      reportError(e, "Couldn't delete the instance");
    }
  };

  const open = (kind: "instance" | "userData" | "mods") =>
    api.openPath({ kind, id: detail.id }).catch((e) => reportError(e, "Couldn't open the folder"));

  return (
    <div className="tab-body settings-tab">
      <section className="card">
        <h3>Name</h3>
        <div className="row gap">
          <input className="input grow" value={name} onChange={(e) => setName(e.target.value)} maxLength={64} />
          <button className="btn" onClick={rename} disabled={saving || !name.trim() || name.trim() === detail.name}>
            {saving ? <Spinner size={14} /> : <Save size={14} />} Save
          </button>
        </div>
        <div className="dim small mt-s">
          Created {timeAgo(detail.createdAt)} · last played {timeAgo(detail.lastPlayed)}
        </div>
      </section>

      <section className="card">
        <h3>Modpack</h3>
        {pack ? (
          <>
            <div className="kv">
              <span>Pack</span>
              <b>
                {pack.name} {pack.version}
              </b>
              <span>Source</span>
              <span className="truncate" title={originText(pack.origin)}>
                {originText(pack.origin)}
              </span>
              <span>Installed</span>
              <span>{timeAgo(pack.installedAt)}</span>
            </div>
            <p className="dim small">
              Updating keeps your worlds, your on/off choices and the mods you added. Config files you've edited are kept
              too.
            </p>
            <div className="row gap wrap">
              {update ? (
                <button className="btn btn-primary" disabled={updating || locked} onClick={() => runUpdate({ kind: "url", url: update.url }, update.sha256)}>
                  {updating ? <Spinner size={14} /> : <ArrowUpCircle size={15} />} Update to {update.latest}
                </button>
              ) : pack.origin?.kind === "folder" ? (
                <button className="btn btn-primary" disabled={updating || locked} onClick={() => runUpdate()}>
                  {updating ? <Spinner size={14} /> : <RefreshCw size={15} />} Re-sync from folder
                </button>
              ) : (
                <button className="btn" disabled={checking} onClick={check}>
                  {checking ? <Spinner size={14} /> : <RefreshCw size={15} />} Check for updates
                </button>
              )}
              <button className="btn" disabled={updating || locked} onClick={() => runUpdate({ kind: "archive" })} title="Update from a .infpack file">
                <FileArchive size={15} /> Update from file…
              </button>
            </div>
            {updating && task && <div className="dim small mt-s truncate">{task.message}</div>}
            {report && <ReportSummary report={report} />}
          </>
        ) : (
          <p className="dim">
            This is a custom instance. Add any mods you like, then export it as a pack to share it with friends.
          </p>
        )}
        <div className="row gap mt-s">
          <button className="btn" onClick={() => setPanel({ kind: "export", id: detail.id })}>
            <Share2 size={15} /> Export as pack…
          </button>
        </div>
      </section>

      <section className="card">
        <h3>Folders</h3>
        <div className="row gap wrap">
          <button className="btn" onClick={() => open("userData")}>
            <FolderOpen size={15} /> Game data (worlds, configs)
          </button>
          <button className="btn" onClick={() => open("mods")}>
            <PackageOpen size={15} /> Mods folder
          </button>
          <button className="btn" onClick={() => open("instance")}>
            <FolderOpen size={15} /> Instance folder
          </button>
        </div>
      </section>

      <section className="card card-danger">
        <h3>Delete instance</h3>
        <p className="dim small">Removes this instance, its mods and its worlds from this computer. This can't be undone.</p>
        <ConfirmButton confirmLabel="Click again to delete" onConfirm={remove} disabled={locked}>
          <Trash2 size={15} /> Delete {detail.name}
        </ConfirmButton>
      </section>
    </div>
  );
}

function originText(origin: PackOrigin | null): string {
  if (!origin) return "Unknown";
  switch (origin.kind) {
    case "url":
      return origin.url;
    case "archive":
      return origin.path;
    case "folder":
      return `${origin.path} (development folder)`;
  }
}

export function ReportSummary({ report }: { report: InstallReport }) {
  const parts: string[] = [];
  if (report.added.length) parts.push(`${report.added.length} added`);
  if (report.updated.length) parts.push(`${report.updated.length} updated`);
  if (report.removed.length) parts.push(`${report.removed.length} removed`);
  parts.push(`${report.unchanged} unchanged`);
  return (
    <div className="report">
      <div>
        <b>Mods:</b> {parts.join(", ")}
      </div>
      {report.added.length > 0 && <div className="dim small">New: {report.added.join(", ")}</div>}
      {report.removed.length > 0 && <div className="dim small">Removed: {report.removed.join(", ")}</div>}
      {report.keptUserFiles.length > 0 && (
        <div className="dim small">Kept your edits to: {report.keptUserFiles.join(", ")}</div>
      )}
      {report.warnings.map((w) => (
        <div key={w} className="warn-text small">
          {w}
        </div>
      ))}
    </div>
  );
}
