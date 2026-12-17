import React from "react";
import { backend, errorText } from "../../lib/backend";
import { hasWarning, type StatusOption } from "../../lib/filters";
import { formatBytes, plural } from "../../lib/format";
import { scanIpod, useApp } from "../../lib/store";
import type { Album, BatchPlan, BatchReport, TrackInfo } from "../../lib/types";
import { Button } from "../ui/Button";
import { ConfirmSheet } from "../ui/ConfirmSheet";
import { ActionBar } from "./ActionBar";
import { Browser, type BrowserTab } from "./Browser";
import { FixAllResult, FixAllSheet } from "./FixAllSheet";
import { FixSheet } from "./FixSheet";
import { TagEditorSheet } from "./TagEditorSheet";

const tabs: BrowserTab[] = [
  { id: "albums", label: "Albums", test: () => true, view: "albums" },
  { id: "songs", label: "Songs", test: () => true, view: "songs" },
  { id: "issues", label: "Issues", test: hasWarning },
];

const statusOptions: StatusOption[] = [
  { value: "all", label: "All", test: () => true },
  { value: "warnings", label: "Warnings", test: hasWarning },
  { value: "split", label: "Split albums", test: (a) => a.issues.some((i) => i.kind === "split") },
  {
    value: "covers",
    label: "Cover problems",
    test: (a) => a.issues.some((i) => ["noCover", "coverNotSafe", "mixedCovers"].includes(i.kind)),
  },
];

export function LibraryScreen({ onBack, initialTab }: { onBack: () => void; initialTab?: string }) {
  const { ipod, device, ipodScan } = useApp();
  const [removing, setRemoving] = React.useState<Album | null>(null);
  const [fixing, setFixing] = React.useState<Album | null>(null);
  const [fixingAll, setFixingAll] = React.useState(false);
  const [batch, setBatch] = React.useState<BatchReport | null>(null);
  // How many albums Fix all would fix; counted again whenever the iPod is read.
  const [fixAllCount, setFixAllCount] = React.useState(0);
  React.useEffect(() => {
    if (!ipod) {
      setFixAllCount(0);
      return;
    }
    let cancelled = false;
    backend()
      .invoke<BatchPlan>("plan_fix_all", { playable: "makePlayable" })
      .then((plan) => !cancelled && setFixAllCount(plan.albums.length))
      .catch(() => !cancelled && setFixAllCount(0));
    return () => {
      cancelled = true;
    };
  }, [ipod]);
  const [opened, setOpened] = React.useState<{
    tracks: TrackInfo[];
    clear: () => void;
    mode: "edit" | "merge";
  } | null>(null);
  const [message, setMessage] = React.useState<string | null>(null);
  const albums = ipod?.albums ?? [];
  const loose = ipod?.loose.length ?? 0;

  function action(album: Album) {
    if (hasWarning(album)) {
      return (
        <Button.Root
          size="compact"
          className="h-8 min-w-20 px-3.5 text-[12px]"
          onClick={() => setFixing(album)}
        >
          Fix
        </Button.Root>
      );
    }
    return (
      <Button.Root
        size="compact"
        className="h-8 min-w-20 px-3.5 text-[12px]"
        disabled={device?.readOnly}
        onClick={() => setRemoving(album)}
      >
        Remove
      </Button.Root>
    );
  }

  return (
    <>
      <Browser
        title="Library"
        side="ipod"
        albums={albums}
        scan={ipodScan}
        scanWhat="the iPod"
        tabs={tabs}
        initialTab={initialTab}
        statusOptions={statusOptions}
        busy={false}
        empty={
          device
            ? "No music in /Music on this iPod yet. Add some with Sync Music."
            : "Mount your iPod to see what is on it."
        }
        banner={
          loose > 0 && (
            <p className="mt-3 rounded-md bg-warning/10 px-3 py-2 text-[12.5px] text-warning">
              {plural(loose, "song")} sit directly in /Music without an album folder. Sort them on
              the Device screen.
            </p>
          )
        }
        tabBanner={(tab) =>
          tab === "issues" && (
            <div className="mt-3 flex justify-end">
              <Button.Root
                size="compact"
                intent="primary"
                disabled={fixAllCount === 0 || device?.readOnly || ipodScan.status === "scanning"}
                onClick={() => setFixingAll(true)}
              >
                Fix all ({fixAllCount})
              </Button.Root>
            </div>
          )
        }
        rowAction={action}
        detailActions={(album) => (
          <Button.Root
            size="compact"
            disabled={device?.readOnly}
            onClick={() => setRemoving(album)}
          >
            Remove from iPod
          </Button.Root>
        )}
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
                : ipod
                  ? `${plural(albums.length, "album")} · ${plural(ipod.trackCount, "song")} · ${formatBytes(ipod.bytes)}`
                  : ""
            }
          >
            {ipod && (
              <>
                <Button.Root
                  size="compact"
                  disabled={!tracks.length || device?.readOnly}
                  onClick={() => setOpened({ tracks, clear, mode: "edit" })}
                >
                  Edit tags…
                </Button.Root>
                <Button.Root
                  size="compact"
                  intent="primary"
                  disabled={!tracks.length || device?.readOnly}
                  onClick={() => setOpened({ tracks, clear, mode: "merge" })}
                >
                  Merge into one album…
                </Button.Root>
              </>
            )}
          </ActionBar>
        )}
      />
      {fixingAll && (
        <FixAllSheet
          albums={albums}
          onFixAlbum={setFixing}
          onClose={() => setFixingAll(false)}
          onDone={(m, report) => {
            setMessage(m);
            if (report) setBatch(report);
          }}
        />
      )}
      {batch && <FixAllResult report={batch} onClose={() => setBatch(null)} onDone={setMessage} />}
      {fixing && (
        <FixSheet
          album={fixing}
          side="ipod"
          onClose={() => setFixing(null)}
          onDone={setMessage}
          onEditTags={(a) => {
            setFixing(null);
            setOpened({ tracks: a.tracks, clear: () => undefined, mode: "edit" });
          }}
        />
      )}
      {opened && (
        <TagEditorSheet
          mode={opened.mode}
          side="ipod"
          tracks={opened.tracks}
          onClose={() => setOpened(null)}
          onDone={(m) => {
            opened.clear();
            setMessage(m);
          }}
        />
      )}
      {removing && (
        <ConfirmSheet
          title="Remove from the iPod?"
          danger
          message={`This deletes ${plural(removing.tracks.length, "file")} in /Music/${removing.folder} from the iPod. Your music folder is not touched.`}
          confirmLabel="Remove"
          onConfirm={async () => {
            try {
              await backend().invoke("remove_ipod_album", { albumId: removing.id });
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
