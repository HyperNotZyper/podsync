import React from "react";
import { backend, errorText } from "../../lib/backend";
import { hasWarning, type StatusOption } from "../../lib/filters";
import { formatBytes, plural } from "../../lib/format";
import { addAlbum, openFolderChoice, scanIpod, toggleSelected, useApp } from "../../lib/store";
import type { Album, TrackInfo } from "../../lib/types";
import { ActionBar } from "../library/ActionBar";
import { Browser, type BrowserTab } from "../library/Browser";
import { FixSheet } from "../library/FixSheet";
import { TagEditorSheet } from "../library/TagEditorSheet";
import { Button } from "../ui/Button";
import { ConfirmSheet } from "../ui/ConfirmSheet";
import { SyncSheet } from "./SyncSheet";

const tabs: BrowserTab[] = [
  { id: "browse", label: "Browse", test: () => true },
  { id: "onIpod", label: "On iPod", test: (a) => a.status !== "new" },
  { id: "issues", label: "Issues", test: hasWarning },
];

const statusOptions: StatusOption[] = [
  { value: "all", label: "All", test: () => true },
  { value: "new", label: "New", test: (a) => a.status === "new" },
  { value: "onIpod", label: "On iPod", test: (a) => a.status !== "new" },
  { value: "warnings", label: "Warnings", test: hasWarning },
];

export function SyncScreen({ onBack }: { onBack: () => void }) {
  const { source, ipod, device, selected, sourceScan, settings, options } = useApp();
  const [syncing, setSyncing] = React.useState<string[] | null>(null);
  const [removing, setRemoving] = React.useState<Album | null>(null);
  const [fixing, setFixing] = React.useState<Album | null>(null);
  const [merging, setMerging] = React.useState<{ tracks: TrackInfo[]; clear: () => void } | null>(
    null,
  );
  const [message, setMessage] = React.useState<string | null>(null);
  // An album that is on the iPod is judged by its copy there: that is what the iPod plays, and what
  // a fix changes. The music folder's own files keep their tags.
  const albums = (source?.albums ?? []).map((a) => {
    const copy =
      a.status === "onIpod" ? ipod?.albums.find((i) => i.folder === a.ipodFolder) : undefined;
    return copy ? { ...a, issues: copy.issues, order: copy.order } : a;
  });
  const chosen = albums.filter((a) => selected.includes(a.id));
  const pending = Object.keys(options.tagEdits).length;
  // The songs a sync would add: the picked ones, else everything not on the iPod yet.
  const songsOf = (album: Album) =>
    album.tracks.filter((t) => (options.songs[album.id] ?? [t.path]).includes(t.path) && !t.onIpod);
  const chosenSongs = chosen.flatMap(songsOf);

  function ipodAlbum(album: Album) {
    return ipod?.albums.find((a) => a.folder === album.ipodFolder);
  }

  /** What Fix works on: the copy on the iPod when the album is there, else the album itself. */
  function fixTarget(album: Album): Album {
    return (album.status === "onIpod" && ipodAlbum(album)) || album;
  }

  /** Songs of an album that are not on the iPod yet, when part of it is there already. */
  function rest(album: Album): string[] | null {
    return album.status === "partial"
      ? album.tracks.filter((t) => !t.onIpod).map((t) => t.path)
      : null;
  }

  function addButton(album: Album, wide = false, picked: string[] = []) {
    const on = selected.includes(album.id);
    const some = options.songs[album.id];
    const addable = picked.filter((p) => !album.tracks.find((t) => t.path === p)?.onIpod);
    let label = on ? "Added" : "Add";
    let paths: string[] | null = rest(album);
    if (wide && addable.length > 0 && addable.length < album.tracks.length) {
      // Songs are ticked in the list: add only those.
      paths = addable;
      label =
        on && some
          ? `Added ${plural(some.length, "song")}`
          : `Add ${addable.length} selected ${addable.length === 1 ? "song" : "songs"}`;
    } else if (wide && album.status === "partial") {
      const n = rest(album)?.length ?? 0;
      label = on ? "Added" : `Add the remaining ${plural(n, "song")}`;
    }
    return (
      <Button.Root
        size="compact"
        intent={on ? "primary" : "neutral"}
        className={wide ? "" : "h-8 min-w-20 px-3.5 text-[12px]"}
        aria-pressed={on}
        onClick={(e) => {
          e.stopPropagation();
          if (on) toggleSelected(album.id);
          else addAlbum(album.id, paths);
        }}
      >
        {label}
      </Button.Root>
    );
  }

  function rowAction(album: Album) {
    if (album.status === "onIpod" && ipodAlbum(album)) {
      return (
        <Button.Root
          size="compact"
          className="h-8 min-w-20 px-3.5 text-[12px]"
          disabled={!device}
          onClick={() => setRemoving(album)}
        >
          Remove
        </Button.Root>
      );
    }
    return addButton(album);
  }

  const empty =
    settings.sourceDirs.length === 0 ? (
      <div className="space-y-3">
        <p className="text-[15px] text-ink">Choose the folder with your music.</p>
        <p>FLAC, MP3, M4A, Opus and more, flat or in subfolders. PodSync only reads it.</p>
        <Button.Root size="compact" intent="primary" onClick={() => void openFolderChoice()}>
          Choose music folder…
        </Button.Root>
      </div>
    ) : (
      "No music found in this folder."
    );

  return (
    <>
      <Browser
        title="Sync Music"
        side="source"
        albums={albums}
        scan={sourceScan}
        scanWhat="your music"
        tabs={tabs}
        statusOptions={statusOptions}
        busy={syncing !== null}
        empty={empty}
        rowAction={(album) => (
          <>
            {hasWarning(album) && (
              <Button.Root
                size="compact"
                className="h-8 min-w-16 px-3.5 text-[12px]"
                onClick={() => setFixing(album)}
              >
                Fix
              </Button.Root>
            )}
            {rowAction(album)}
          </>
        )}
        detailActions={(album, picked) => (
          <>
            {album.status === "onIpod" && ipodAlbum(album) && (
              <Button.Root size="compact" disabled={!device} onClick={() => setRemoving(album)}>
                Remove from iPod
              </Button.Root>
            )}
            {album.status !== "onIpod" && addButton(album, true, picked)}
          </>
        )}
        detailAlbum={(album) => {
          const copy = album.status === "onIpod" ? ipodAlbum(album) : undefined;
          return copy
            ? {
                album: copy,
                side: "ipod",
                note: "These are the songs on your iPod, as the iPod sees them.",
              }
            : null;
        }}
        onFix={setFixing}
        onBack={onBack}
        onMessage={setMessage}
        actionBar={({ tracks, clear }) => (
          <ActionBar
            message={message}
            onMessage={setMessage}
            summary={
              tracks.length
                ? `${plural(tracks.length, "song")} selected`
                : chosen.length
                  ? `${plural(chosen.length, "album")}${chosen.some((a) => options.songs[a.id] || a.status === "partial") ? ` · ${plural(chosenSongs.length, "song")}` : ""} · ${formatBytes(chosenSongs.reduce((n, t) => n + t.size, 0))}${pending ? ` · ${plural(pending, "pending tag change")}` : ""}`
                  : device
                    ? "Add albums to sync them."
                    : "Mount your iPod to sync."
            }
          >
            {tracks.length > 0 && (
              <Button.Root size="compact" onClick={() => setMerging({ tracks, clear })}>
                Merge into one album…
              </Button.Root>
            )}
            <Button.Root
              intent="primary"
              className="h-8 px-6"
              disabled={!chosen.length || !device || device.readOnly || syncing !== null}
              onClick={() => {
                setMessage(null);
                setSyncing(chosen.map((a) => a.id));
              }}
            >
              Sync
            </Button.Root>
          </ActionBar>
        )}
      />
      {fixing && (
        <FixSheet
          album={fixTarget(fixing)}
          side={fixing.status === "onIpod" && ipodAlbum(fixing) ? "ipod" : "source"}
          onClose={() => setFixing(null)}
          onDone={setMessage}
        />
      )}
      {syncing && <SyncSheet albumIds={syncing} onClose={() => setSyncing(null)} />}
      {merging && (
        <TagEditorSheet
          mode="merge"
          side="source"
          tracks={merging.tracks}
          onClose={() => setMerging(null)}
          onDone={(m) => {
            merging.clear();
            setMessage(m);
          }}
        />
      )}
      {removing && (
        <ConfirmSheet
          title="Remove from the iPod?"
          danger
          message={`This deletes ${plural(ipodAlbum(removing)?.tracks.length ?? 0, "file")} of “${removing.title}” from /Music/${removing.ipodFolder} on the iPod. Your music folder is not touched.`}
          confirmLabel="Remove"
          onConfirm={async () => {
            const target = ipodAlbum(removing);
            if (!target) return;
            try {
              await backend().invoke("remove_ipod_album", { albumId: target.id });
              setMessage(`Removed “${removing.title}” from the iPod.`);
            } catch (e) {
              setMessage(errorText(e));
            }
            await scanIpod();
          }}
          onClose={() => setRemoving(null)}
        />
      )}
    </>
  );
}
