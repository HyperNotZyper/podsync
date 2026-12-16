import React from "react";
import { backend, errorText } from "../../lib/backend";
import { hasWarning, type StatusOption } from "../../lib/filters";
import { formatBytes, plural } from "../../lib/format";
import { openFolderChoice, scanIpod, toggleSelected, useApp } from "../../lib/store";
import type { Album, TrackInfo } from "../../lib/types";
import { ActionBar } from "../library/ActionBar";
import { Browser, type BrowserTab } from "../library/Browser";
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
  const [merging, setMerging] = React.useState<{ tracks: TrackInfo[]; clear: () => void } | null>(
    null,
  );
  const [message, setMessage] = React.useState<string | null>(null);
  const albums = source?.albums ?? [];
  const chosen = albums.filter((a) => selected.includes(a.id));
  const pending = Object.keys(options.tagEdits).length;

  function ipodAlbum(album: Album) {
    return ipod?.albums.find((a) => a.folder === album.ipodFolder);
  }

  function addButton(album: Album, wide = false) {
    const on = selected.includes(album.id);
    return (
      <Button.Root
        size="compact"
        intent={on ? "primary" : "neutral"}
        className={wide ? "" : "h-8 min-w-20 px-3.5 text-[12px]"}
        aria-pressed={on}
        onClick={(e) => {
          e.stopPropagation();
          toggleSelected(album.id);
        }}
      >
        {on ? "Added" : "Add"}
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
        rowAction={(album, open) => (
          <>
            {hasWarning(album) && (
              <Button.Root
                size="compact"
                className="h-8 min-w-16 px-3.5 text-[12px]"
                onClick={open}
              >
                Fix
              </Button.Root>
            )}
            {rowAction(album)}
          </>
        )}
        detailActions={(album) => (
          <>
            {album.status === "onIpod" && ipodAlbum(album) && (
              <Button.Root size="compact" disabled={!device} onClick={() => setRemoving(album)}>
                Remove from iPod
              </Button.Root>
            )}
            {album.status !== "onIpod" && addButton(album, true)}
          </>
        )}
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
                  ? `${plural(chosen.length, "album")} · ${formatBytes(chosen.reduce((n, a) => n + a.size, 0))}${pending ? ` · ${plural(pending, "pending tag change")}` : ""}`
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
