import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { FolderOpen, Puzzle, Search, SlidersHorizontal } from "lucide-react";
import { api } from "../lib/api";
import { useLauncher, type InstanceTab } from "../lib/store";
import type { InstanceDetail, ManualDownload } from "../lib/types";
import { Avatar, Modal, Spinner } from "../components/ui";
import { ModsTab } from "./ModsTab";
import { BrowseTab } from "./BrowseTab";
import { InstanceSettingsTab } from "./InstanceSettingsTab";
import { ManualDownloadsDialog } from "./ManualDownloads";

/** Serialises backend operations on one instance (the backend rejects overlapping ones). */
export function useOpQueue() {
  const tail = useRef<Promise<unknown>>(Promise.resolve());
  return useCallback(<R,>(fn: () => Promise<R>): Promise<R> => {
    const next = tail.current.then(fn, fn);
    tail.current = next.catch(() => {});
    return next;
  }, []);
}

export function InstancePanel({ id, tab }: { id: string; tab?: InstanceTab }) {
  const { setPanel, refreshInstances, reportError, progress } = useLauncher();
  const [detail, setDetail] = useState<InstanceDetail | null>(null);
  const [current, setCurrent] = useState<InstanceTab>(tab ?? "mods");
  const [manual, setManual] = useState<ManualDownload[]>([]);
  const queue = useOpQueue();

  useEffect(() => setCurrent(tab ?? "mods"), [tab, id]);

  const reload = useCallback(async () => {
    try {
      setDetail(await api.getInstance(id));
    } catch (e) {
      reportError(e, "Couldn't open the instance");
      setPanel(null);
    }
  }, [id, reportError, setPanel]);

  useEffect(() => {
    setDetail(null);
    reload();
  }, [reload]);

  // Reload after background work on this instance finishes.
  const stages = [progress[`mod:${id}`]?.stage, progress[`update:${id}`]?.stage].join();
  useEffect(() => {
    if (stages.includes("done")) reload();
  }, [stages, reload]);

  const close = () => {
    setPanel(null);
    refreshInstances();
  };

  const subtitle = detail
    ? detail.pack
      ? `${detail.pack.name} ${detail.pack.version} · ${detail.enabledModCount}/${detail.modCount} mods enabled`
      : `Custom instance · ${detail.enabledModCount}/${detail.modCount} mods enabled`
    : "";

  return (
    <Modal
      wide
      title={detail?.name ?? "Loading…"}
      subtitle={subtitle}
      icon={detail ? <Avatar src={detail.branding.icon} name={detail.name} size={40} /> : <Spinner size={20} />}
      onClose={close}
    >
      <div className="tabs" role="tablist">
        <TabButton active={current === "mods"} onClick={() => setCurrent("mods")} icon={<Puzzle size={15} />}>
          Mods{detail ? <span className="tab-count">{detail.modCount}</span> : null}
        </TabButton>
        <TabButton active={current === "browse"} onClick={() => setCurrent("browse")} icon={<Search size={15} />}>
          Browse CurseForge
        </TabButton>
        <TabButton active={current === "settings"} onClick={() => setCurrent("settings")} icon={<SlidersHorizontal size={15} />}>
          Instance
        </TabButton>
        <div className="tabs-spacer" />
        {detail && (
          <button className="btn btn-ghost btn-sm" onClick={() => api.openPath({ kind: "userData", id }).catch((e) => reportError(e))}>
            <FolderOpen size={14} /> Open folder
          </button>
        )}
      </div>
      {!detail ? (
        <div className="center-fill">
          <Spinner size={22} />
        </div>
      ) : current === "mods" ? (
        <ModsTab detail={detail} setDetail={setDetail} reload={reload} queue={queue} onBrowse={() => setCurrent("browse")} onManual={setManual} />
      ) : current === "browse" ? (
        <BrowseTab detail={detail} reload={reload} queue={queue} onManual={setManual} />
      ) : (
        <InstanceSettingsTab detail={detail} reload={reload} queue={queue} onManual={setManual} />
      )}
      {manual.length > 0 && (
        <ManualDownloadsDialog
          instanceId={id}
          items={manual}
          queue={queue}
          onClose={() => {
            setManual([]);
            reload();
          }}
        />
      )}
    </Modal>
  );
}

function TabButton({
  active,
  onClick,
  icon,
  children,
}: {
  active: boolean;
  onClick: () => void;
  icon: ReactNode;
  children: ReactNode;
}) {
  return (
    <button className={`tab ${active ? "active" : ""}`} role="tab" aria-selected={active} onClick={onClick}>
      {icon}
      {children}
    </button>
  );
}
