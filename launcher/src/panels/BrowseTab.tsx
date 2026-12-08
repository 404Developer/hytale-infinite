import { useEffect, useRef, useState } from "react";
import { Check, Download, ExternalLink, KeyRound, Plus, Search } from "lucide-react";
import { api } from "../lib/api";
import { useLauncher } from "../lib/store";
import { formatCount, formatDate, isUrl } from "../lib/format";
import type { CfCategory, CfMod, InstanceDetail, ManualDownload, SortField } from "../lib/types";
import { Avatar, EmptyState, Spinner, useDebounced } from "../components/ui";

const PAGE_SIZE = 20;

export function BrowseTab(props: {
  detail: InstanceDetail;
  reload: () => Promise<void>;
  queue: <R>(fn: () => Promise<R>) => Promise<R>;
  onManual: (items: ManualDownload[]) => void;
}) {
  const { cfStatus, setPanel } = useLauncher();
  if (!cfStatus?.configured) {
    return (
      <div className="tab-body">
        <EmptyState icon={<KeyRound size={30} />} title="Connect CurseForge">
          Browsing CurseForge needs a free CurseForge API key. Add yours in Settings.
          <div className="row gap center mt">
            <button className="btn btn-primary" onClick={() => setPanel({ kind: "settings" })}>
              Open Settings
            </button>
          </div>
        </EmptyState>
      </div>
    );
  }
  return <Browser {...props} />;
}

function Browser({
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
  const { reportError, toast, progress } = useLauncher();
  const [query, setQuery] = useState("");
  const debounced = useDebounced(query.trim(), 350);
  const [sort, setSort] = useState<SortField>("popularity");
  const [category, setCategory] = useState<number | null>(null);
  const [categories, setCategories] = useState<CfCategory[]>([]);
  const [results, setResults] = useState<CfMod[]>([]);
  const [total, setTotal] = useState(0);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [installing, setInstalling] = useState<number | null>(null);
  const request = useRef(0);

  useEffect(() => {
    api
      .cfCategories()
      .then((cats) => setCategories(cats.filter((c) => c.name && c.parentCategoryId !== null).sort((a, b) => a.name.localeCompare(b.name))))
      .catch(() => setCategories([]));
  }, []);

  const fetchPage = async (index: number) => {
    const n = ++request.current;
    setLoading(true);
    setError(null);
    try {
      const page = await api.cfSearch({ query: debounced, categoryId: category, sort, index, pageSize: PAGE_SIZE });
      if (n !== request.current) return;
      setResults((prev) => (index === 0 ? page.data : [...prev, ...page.data]));
      setTotal(page.pagination.totalCount);
    } catch (e) {
      if (n !== request.current) return;
      setError((e as { message?: string }).message ?? String(e));
      if (index === 0) setResults([]);
    } finally {
      if (n === request.current) setLoading(false);
    }
  };

  useEffect(() => {
    fetchPage(0);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [debounced, sort, category]);

  const installedIds = new Set(detail.mods.flatMap((m) => (m.source.type === "curseforge" ? [m.source.projectId] : [])));
  const task = progress[`mod:${detail.id}`];

  const install = async (mod: CfMod) => {
    setInstalling(mod.id);
    try {
      const report = await queue(() => api.cfInstall(detail.id, mod.id));
      const extra = report.added.filter((n) => n !== mod.name);
      if (report.added.length || report.updated.length) {
        toast({
          kind: "success",
          title: `Added ${mod.name}`,
          body: extra.length ? `Also added required mods: ${extra.join(", ")}` : undefined,
        });
      } else if (report.skipped.length) {
        toast({ kind: "info", title: `${mod.name} is already installed` });
      }
      if (report.manualDownloads.length) onManual(report.manualDownloads);
      await reload();
    } catch (e) {
      reportError(e, `Couldn't add ${mod.name}`);
    } finally {
      setInstalling(null);
    }
  };

  return (
    <div className="tab-body browse-tab">
      <div className="toolbar">
        <div className="search grow">
          <Search size={15} />
          <input value={query} onChange={(e) => setQuery(e.target.value)} placeholder="Search Hytale mods on CurseForge" spellCheck={false} autoFocus />
          {loading && <Spinner size={14} />}
        </div>
        <select className="input select-native" value={category ?? ""} onChange={(e) => setCategory(e.target.value ? Number(e.target.value) : null)}>
          <option value="">All categories</option>
          {categories.map((c) => (
            <option key={c.id} value={c.id}>
              {c.name}
            </option>
          ))}
        </select>
        <select className="input select-native" value={sort} onChange={(e) => setSort(e.target.value as SortField)}>
          <option value="popularity">Popular</option>
          <option value="totalDownloads">Most downloaded</option>
          <option value="lastUpdated">Recently updated</option>
          <option value="releasedDate">Newest</option>
          <option value="name">Name</option>
        </select>
      </div>

      {task && installing !== null && (
        <div className="banner">
          <Spinner size={14} /> <span className="truncate">{task.message}</span>
        </div>
      )}

      <div className="cf-list">
        {error && <div className="banner banner-error">{error}</div>}
        {!loading && !error && results.length === 0 && <div className="dim pad">No mods found.</div>}
        {results.map((mod) => {
          const installed = installedIds.has(mod.id);
          const busy = installing === mod.id;
          return (
            <div key={mod.id} className="cf-row">
              <Avatar src={mod.logo?.thumbnailUrl} name={mod.name} size={48} />
              <div className="cf-main">
                <div className="cf-name">
                  <span className="truncate">{mod.name}</span>
                  {mod.authors[0] && <span className="dim cf-author">by {mod.authors.map((a) => a.name).join(", ")}</span>}
                </div>
                <div className="cf-summary">{mod.summary}</div>
                <div className="cf-meta dim">
                  <span>
                    <Download size={11} /> {formatCount(mod.downloadCount)}
                  </span>
                  {mod.dateModified && <span>Updated {formatDate(mod.dateModified)}</span>}
                  {mod.allowModDistribution === false && <span title="The author only allows downloads from the CurseForge website">Manual download</span>}
                </div>
              </div>
              <div className="cf-actions">
                {isUrl(mod.links.websiteUrl) && (
                  <button className="icon-btn" title="Open on CurseForge" onClick={() => api.openUrl(mod.links.websiteUrl!).catch(() => {})}>
                    <ExternalLink size={15} />
                  </button>
                )}
                {installed ? (
                  <span className="pill pill-ok">
                    <Check size={12} /> Installed
                  </span>
                ) : (
                  <button className="btn btn-primary btn-sm" disabled={installing !== null || detail.playing} onClick={() => install(mod)}>
                    {busy ? <Spinner size={14} /> : <Plus size={14} />} Add
                  </button>
                )}
              </div>
            </div>
          );
        })}
        {results.length > 0 && results.length < total && (
          <div className="row center pad">
            <button className="btn" disabled={loading} onClick={() => fetchPage(results.length)}>
              {loading ? <Spinner size={14} /> : null} Load more
            </button>
          </div>
        )}
      </div>
    </div>
  );
}
