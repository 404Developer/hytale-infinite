import { useState } from "react";
import { Download, ExternalLink, FolderInput } from "lucide-react";
import { api } from "../lib/api";
import { useLauncher } from "../lib/store";
import type { ManualDownload } from "../lib/types";
import { Modal, Spinner } from "../components/ui";

/**
 * Some CurseForge authors don't allow other apps to download their files. Those have to be
 * downloaded from the CurseForge website by the player; then we pick them up from Downloads.
 */
export function ManualDownloadsDialog({
  instanceId,
  items,
  queue,
  onClose,
}: {
  instanceId: string;
  items: ManualDownload[];
  queue: <R>(fn: () => Promise<R>) => Promise<R>;
  onClose: () => void;
}) {
  const { toast, reportError } = useLauncher();
  const [importing, setImporting] = useState(false);
  const [remaining, setRemaining] = useState(items);

  const importNow = async () => {
    setImporting(true);
    try {
      const found = await queue(() => api.importManualDownloads(instanceId));
      if (found.length === 0) {
        toast({ kind: "info", title: "Nothing found yet", body: "Download the files first; we look in your Downloads folder and on the Desktop." });
      } else {
        toast({ kind: "success", title: `Imported ${found.length} mod${found.length > 1 ? "s" : ""}`, body: found.join(", ") });
        const left = remaining.filter((m) => !found.includes(m.name) && !found.includes(m.fileName));
        setRemaining(left);
        if (left.length === 0) onClose();
      }
    } catch (e) {
      reportError(e, "Couldn't import the downloads");
    } finally {
      setImporting(false);
    }
  };

  return (
    <Modal
      title="Download these mods by hand"
      icon={<Download size={20} />}
      onClose={onClose}
      footer={
        <>
          <button className="btn" onClick={onClose}>
            Later
          </button>
          <button className="btn btn-primary" onClick={importNow} disabled={importing}>
            {importing ? <Spinner size={14} /> : <FolderInput size={15} />} Import from Downloads
          </button>
        </>
      }
    >
      <p className="dim">
        The authors of these mods only allow downloads from the CurseForge website. Open each page, download the file
        shown (keep its name), then press <b>Import from Downloads</b>.
      </p>
      <div className="manual-list">
        {remaining.map((m) => (
          <div key={m.modKey} className="manual-item">
            <div className="manual-text">
              <div className="manual-name">{m.name}</div>
              <div className="manual-file dim truncate">{m.fileName}</div>
            </div>
            <button className="btn btn-sm" onClick={() => api.openUrl(m.pageUrl).catch((e) => reportError(e))}>
              <ExternalLink size={14} /> Open page
            </button>
          </div>
        ))}
      </div>
    </Modal>
  );
}
