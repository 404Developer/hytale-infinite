import { useEffect, useState, type ReactNode } from "react";
import { ArrowUpRight, Boxes, Hammer, Infinity as InfinityIcon, Newspaper, Search } from "lucide-react";
import { api, assetUrl } from "../lib/api";
import { useLauncher } from "../lib/store";
import { formatDate, isUrl } from "../lib/format";
import { VANILLA, type NewsItem } from "../lib/types";
import { Modal } from "./ui";

type Art = "welcome" | "create" | "pack" | "browse";

interface Card {
  key: string;
  title: string;
  body: string;
  date?: string | null;
  image?: string | null;
  art?: Art;
  onOpen?: () => void;
}

const OFFICIAL_NEWS_URL = "https://hytale.com/news";
const newsCache = new Map<string, NewsItem[]>();

function useNews(feed: string | null | undefined): NewsItem[] | null {
  const [items, setItems] = useState<NewsItem[] | null>(() => (feed ? (newsCache.get(feed) ?? null) : null));
  useEffect(() => {
    if (!feed || !feed.startsWith("https://")) {
      setItems(null);
      return;
    }
    const cached = newsCache.get(feed);
    setItems(cached ?? null);
    if (cached) return;
    let cancelled = false;
    api
      .getNews(feed)
      .then((r) => {
        newsCache.set(feed, r);
        if (!cancelled) setItems(r);
      })
      .catch(() => {
        if (!cancelled) setItems([]);
      });
    return () => {
      cancelled = true;
    };
  }, [feed]);
  return items;
}

export function NewsCards() {
  const { target, targetInstance, settings, setPanel } = useLauncher();
  const [showAll, setShowAll] = useState(false);
  const feed = target === VANILLA ? settings?.newsFeed : targetInstance?.news;
  const items = useNews(feed);

  const openUrl = (url: string) => api.openUrl(url).catch(() => {});
  const fromFeed: Card[] = (items ?? []).map((n, i) => ({
    key: `${i}:${n.title}`,
    title: n.title,
    body: n.summary ?? "",
    date: n.date,
    image: n.image,
    art: (["welcome", "browse", "create", "pack"] as const)[i % 4],
    onOpen: isUrl(n.url) ? () => openUrl(n.url!) : undefined,
  }));

  let fallback: Card[];
  if (targetInstance) {
    const inst = targetInstance;
    fallback = [
      {
        key: "pack",
        title: inst.pack ? `${inst.pack.name} ${inst.pack.version}` : inst.name,
        body:
          inst.summary ??
          `${inst.enabledModCount} of ${inst.modCount} mods enabled. Choose which mods to play with, or add your own.`,
        image: inst.branding.background,
        art: "pack",
        onOpen: () => setPanel({ kind: "instance", id: inst.id, tab: "mods" }),
      },
      {
        key: "browse",
        title: "Add mods from CurseForge",
        body: `Search CurseForge and add mods to ${inst.name}. Required dependencies come along automatically.`,
        art: "browse",
        onOpen: () => setPanel({ kind: "instance", id: inst.id, tab: "browse" }),
      },
    ];
  } else {
    fallback = [
      {
        key: "welcome",
        title: "Welcome to Hytale: Infinite",
        body: "Play Hytale or any modpack from one place. Sign-in stays in the Hytale Launcher.",
        art: "welcome",
        onOpen: () => setPanel({ kind: "packs" }),
      },
      {
        key: "create",
        title: "Make your own pack",
        body: "Create an instance, add mods from CurseForge, then export it as an .infpack anyone can install.",
        art: "create",
        onOpen: () => setPanel({ kind: "newInstance" }),
      },
    ];
  }

  const cards = fromFeed.length > 0 ? fromFeed : fallback;
  const viewAll: (() => void) | null =
    fromFeed.length > 2
      ? () => setShowAll(true)
      : target === VANILLA
        ? () => openUrl(OFFICIAL_NEWS_URL)
        : isUrl(targetInstance?.links.website)
          ? () => openUrl(targetInstance!.links.website!)
          : null;

  return (
    <>
      <section className="news" aria-label="News">
        {viewAll && (
          <button className="news-viewall" onClick={viewAll}>
            View All <ArrowUpRight size={14} />
          </button>
        )}
        <div className="news-row">
          {cards.slice(0, 2).map((c) => (
            <NewsCard key={c.key} card={c} />
          ))}
        </div>
      </section>
      {showAll && (
        <Modal title="News" icon={<Newspaper size={20} />} onClose={() => setShowAll(false)} wide>
          <div className="news-list">
            {fromFeed.map((c) => (
              <button key={c.key} className="news-list-item" onClick={c.onOpen} disabled={!c.onOpen}>
                <CardImage card={c} />
                <div className="news-list-text">
                  <div className="news-title">{c.title}</div>
                  {c.date && <div className="news-date">{formatDate(c.date)}</div>}
                  <div className="news-body">{c.body}</div>
                </div>
              </button>
            ))}
          </div>
        </Modal>
      )}
    </>
  );
}

function NewsCard({ card }: { card: Card }) {
  return (
    <button className="news-card" onClick={card.onOpen} disabled={!card.onOpen}>
      <CardImage card={card} />
      <div className="news-text">
        <div className="news-title">{card.title}</div>
        <div className="news-body">{card.body}</div>
      </div>
    </button>
  );
}

const ART_ICONS: Record<Art, ReactNode> = {
  welcome: <InfinityIcon size={64} strokeWidth={2.2} />,
  create: <Hammer size={54} strokeWidth={2} />,
  pack: <Boxes size={56} strokeWidth={2} />,
  browse: <Search size={52} strokeWidth={2.2} />,
};

function CardImage({ card }: { card: Card }) {
  const url = assetUrl(card.image);
  const [failed, setFailed] = useState(false);
  useEffect(() => setFailed(false), [url]);
  if (url && !failed) {
    return (
      <div className="news-image">
        <img src={url} alt="" draggable={false} loading="lazy" onError={() => setFailed(true)} />
      </div>
    );
  }
  const art = card.art ?? "welcome";
  return (
    <div className={`news-image news-art art-${art}`}>
      <div className="art-grid" />
      <div className="art-icon">{ART_ICONS[art]}</div>
    </div>
  );
}
