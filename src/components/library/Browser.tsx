// The list screen of the RepriseOS Installer's ExtensionsScreen (GPL-3.0),
// shared by Sync Music (library albums) and Library (albums on the iPod).
import React from "react";
import { useHeadingFocus } from "../../hooks/useHeadingFocus";
import {
  artistsOf,
  defaultFilters,
  type Filters,
  filterAlbums,
  type StatusOption,
  songsOf,
} from "../../lib/filters";
import type { ScanState } from "../../lib/store";
import type { Album, TrackInfo } from "../../lib/types";
import { Sheet } from "../ui/Sheet";
import { AlbumDetails } from "./AlbumDetails";
import { AlbumRow } from "./AlbumRow";
import { ArtistList } from "./ArtistList";
import { BrowserSidebar } from "./BrowserSidebar";
import { BrowserToolbar } from "./BrowserToolbar";
import { ScanNotice } from "./ScanNotice";
import { SongTable } from "./SongTable";

const pageSize = 40;

const centre = () => new DOMRect(window.innerWidth / 2, window.innerHeight / 2, 0, 0);

export interface BrowserTab {
  id: string;
  label: string;
  /** Which albums the tab lists. */
  test: (album: Album) => boolean;
  /** Tabs that are views ("songs") rather than filters. */
  view?: Filters["view"];
}

interface BrowserProps {
  title: string;
  side: "source" | "ipod";
  albums: Album[];
  scan: ScanState;
  scanWhat: string;
  tabs: BrowserTab[];
  initialTab?: string;
  statusOptions: StatusOption[];
  busy: boolean;
  empty: React.ReactNode;
  /** The button(s) at the end of a row; `open` shows the album's details. */
  rowAction: (album: Album, open: () => void) => React.ReactNode;
  /** The buttons in an album's details; `chosen` are the songs ticked there. */
  detailActions: (album: Album, chosen: string[]) => React.ReactNode;
  /** The bar at the bottom; gets the songs ticked in the Songs view. */
  actionBar: (songs: { tracks: TrackInfo[]; clear: () => void }) => React.ReactNode;
  banner?: React.ReactNode;
  /** Extra content for the top of the list of one tab, such as "Fix all" on Issues. */
  tabBanner?: (tab: string) => React.ReactNode;
  /** Opens the Fix dialog for an album. */
  onFix: (album: Album) => void;
  /** An album whose details show something else: the iPod copy of a song-by-song match. */
  detailAlbum?: (album: Album) => { album: Album; side: "source" | "ipod"; note: string } | null;
  onBack: () => void;
  onMessage: (message: string) => void;
}

export function Browser(props: BrowserProps) {
  const { side, albums, tabs, statusOptions } = props;
  const headingRef = useHeadingFocus();
  const list = React.useRef<HTMLDivElement>(null);
  const [filters, setFilters] = React.useState<Filters>(() => {
    const tab = props.initialTab ?? tabs[0]?.id ?? "";
    const view = tabs.find((t) => t.id === tab)?.view ?? "albums";
    return { ...defaultFilters(tab), view };
  });
  const [open, setOpen] = React.useState<{ id: string; origin: DOMRect } | null>(null);
  const [limit, setLimit] = React.useState(pageSize);
  const [songs, setSongs] = React.useState<Set<string>>(new Set());

  const tab = tabs.find((t) => t.id === filters.tab) ?? tabs[0];
  const visible = filterAlbums(albums, filters, tab?.test ?? (() => true), statusOptions);
  const openAlbum = open ? albums.find((a) => a.id === open.id) : undefined;
  const view = openAlbum ? props.detailAlbum?.(openAlbum) : null;

  function change(patch: Partial<Filters>) {
    setFilters((f) => ({ ...f, ...patch }));
    setLimit(pageSize);
    list.current?.scrollTo(0, 0);
  }

  function chooseTab(id: string) {
    const next = tabs.find((t) => t.id === id);
    change({
      tab: id,
      ...(next?.view
        ? { view: next.view }
        : filters.view === "songs" && tab?.view
          ? { view: "albums" }
          : {}),
    });
  }

  // Load more rows as the list scrolls, like the extension catalog.
  const end = React.useRef<HTMLDivElement>(null);
  const total = filters.view === "songs" ? Number.POSITIVE_INFINITY : visible.length;
  const hasMore = filters.view === "albums" && limit < total;
  React.useEffect(() => {
    const marker = end.current;
    if (!hasMore || !marker) return;
    if (typeof IntersectionObserver === "undefined") {
      setLimit(visible.length);
      return;
    }
    const observer = new IntersectionObserver(
      ([entry]) => {
        if (entry?.isIntersecting) {
          observer.disconnect();
          setLimit((l) => l + pageSize);
        }
      },
      { root: list.current, rootMargin: "0px 0px 400px" },
    );
    observer.observe(marker);
    return () => observer.disconnect();
  }, [hasMore, visible.length]);

  const songRows = filters.view === "songs" ? songsOf(visible, filters.query) : [];
  const ticked = songRows.filter((r) => songs.has(r.track.path)).map((r) => r.track);

  return (
    <section className="flex h-full flex-col text-left" aria-labelledby="browser-title">
      <h1 className="sr-only" id="browser-title" ref={headingRef} tabIndex={-1}>
        {props.title}
      </h1>
      <BrowserToolbar
        label={`${props.title} view`}
        tabs={tabs.map((t) => ({
          id: t.id,
          label: t.label,
          count: t.id === "issues" ? albums.filter(t.test).length : undefined,
        }))}
        tab={filters.tab}
        query={filters.query}
        disabled={props.busy}
        onTab={chooseTab}
        onQuery={(query) => change({ query })}
        onBack={props.onBack}
      />
      <div className="flex min-h-0 flex-1">
        <BrowserSidebar
          filters={filters}
          statusOptions={statusOptions}
          busy={props.busy}
          change={change}
        />
        <div ref={list} className="min-w-0 flex-1 overflow-y-auto bg-panel px-4 pb-5 text-[13px]">
          {props.banner}
          {props.tabBanner?.(filters.tab)}
          <ScanNotice scan={props.scan} what={props.scanWhat} />
          {filters.artist && (
            <p className="mt-3 flex items-center gap-2 text-[13px] text-body">
              Albums by <strong className="text-ink">{filters.artist}</strong>
              <button
                type="button"
                className="cursor-pointer text-focus hover:underline"
                onClick={() => change({ artist: null, view: "artists" })}
              >
                All artists
              </button>
            </p>
          )}
          {albums.length === 0 && props.scan.status !== "scanning" ? (
            <div className="py-12 text-center text-body">{props.empty}</div>
          ) : visible.length === 0 && props.scan.status !== "scanning" ? (
            <p className="py-12 text-center text-body">
              {filters.query ? "No results found." : "No albums match these filters."}
            </p>
          ) : filters.view === "artists" ? (
            <ArtistList
              artists={artistsOf(visible)}
              onOpen={(artist) => change({ artist, view: "albums" })}
            />
          ) : filters.view === "songs" ? (
            <SongTable
              rows={songRows}
              limit={2000}
              selected={songs}
              onOpenAlbum={(album, origin) => setOpen({ id: album.id, origin })}
              onToggle={(path) => {
                const next = new Set(songs);
                if (next.has(path)) next.delete(path);
                else next.add(path);
                setSongs(next);
              }}
              onToggleAll={(paths, on) => setSongs(on ? new Set(paths) : new Set())}
            />
          ) : (
            <ul>
              {visible.slice(0, limit).map((album) => (
                <AlbumRow
                  key={album.id}
                  album={album}
                  side={side}
                  action={props.rowAction(album, () => setOpen({ id: album.id, origin: centre() }))}
                  onOpen={(origin) => setOpen({ id: album.id, origin })}
                />
              ))}
            </ul>
          )}
          {hasMore && <div ref={end} aria-hidden="true" className="h-px" />}
        </div>
      </div>
      {props.actionBar({ tracks: ticked, clear: () => setSongs(new Set()) })}

      {open && openAlbum && (
        <Sheet large label={openAlbum.title} origin={open.origin} onDismiss={() => setOpen(null)}>
          <AlbumDetails
            key={openAlbum.id}
            album={view?.album ?? openAlbum}
            side={view?.side ?? side}
            note={view?.note}
            actions={(chosen) => props.detailActions(openAlbum, chosen)}
            onFix={() => props.onFix(openAlbum)}
            onMessage={props.onMessage}
          />
        </Sheet>
      )}
    </section>
  );
}
