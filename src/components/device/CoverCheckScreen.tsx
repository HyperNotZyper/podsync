import React from "react";
import { useHeadingFocus } from "../../hooks/useHeadingFocus";
import { backend, errorText } from "../../lib/backend";
import { COVER_CHECK_NOTE, NO_LOG, STATUS_TEXT } from "../../lib/coverText";
import { formatBytes } from "../../lib/format";
import { useApp } from "../../lib/store";
import type { CoverAsk, CoverRow, CoverScan, CoverStatus, FolderSyncLog } from "../../lib/types";
import { AlbumCover } from "../library/AlbumCover";
import { CoverFixSheet } from "../library/CoverFixSheet";
import { Button } from "../ui/Button";

type Filter = "all" | CoverStatus;

const FILTERS: [Filter, string][] = [
  ["all", "All"],
  ["ok", "OK"],
  ["needsFix", "Needs fix"],
  ["rejected", "Rejected by iPod"],
  ["markedWrong", "Marked as wrong"],
  ["noCover", "No cover file"],
  ["unreadable", "Unreadable"],
  ["waiting", "Waiting for the iPod"],
];

/** Rows of one filter; "OK" also holds the covers the last run did not reject after a fix. */
function inFilter(row: CoverRow, filter: Filter) {
  if (filter === "all") return true;
  if (filter === "ok") return row.status === "ok" || row.status === "notRejected";
  return row.status === filter;
}

const BADGE: Record<CoverStatus, string> = {
  ok: "text-success",
  notRejected: "text-success",
  waiting: "text-body",
  needsFix: "text-warning",
  rejected: "text-error",
  markedWrong: "text-warning",
  noCover: "text-body",
  unreadable: "text-error",
};

function facts(row: CoverRow) {
  const f = row.facts;
  if (!f) return null;
  const parts = [`${f.format} ${f.width}×${f.height}`];
  if (f.coding) parts.push(f.coding, `sampling ${f.sampling}`);
  parts.push(formatBytes(f.bytes));
  return parts.join(", ");
}

/**
 * Cover Check: every album's cover on the iPod, read-only. "OK" never means "verified on the iPod":
 * PodSync only knows the file and what the last Folder Sync run wrote in its log.
 */
export function CoverCheckScreen({ onBack }: { onBack: () => void }) {
  const { ipod } = useApp();
  const headingRef = useHeadingFocus();
  const [scan, setScan] = React.useState<CoverScan | null>(null);
  const [log, setLog] = React.useState<FolderSyncLog | null>(null);
  const [scanning, setScanning] = React.useState(false);
  const [progress, setProgress] = React.useState<{ done: number; total: number } | null>(null);
  const [filter, setFilter] = React.useState<Filter>("all");
  const [error, setError] = React.useState<string | null>(null);
  const [message, setMessage] = React.useState<string | null>(null);
  const [fix, setFix] = React.useState<{ title: string; asks: CoverAsk[] } | null>(null);
  const [version, setVersion] = React.useState(0);

  React.useEffect(() => {
    if (!ipod || version < 0) return;
    let cancelled = false;
    const channel = backend().createChannel<{ done: number; total: number }>();
    channel.onmessage = (p) => !cancelled && setProgress(p);
    setScanning(true);
    setError(null);
    Promise.all([
      backend().invoke<CoverScan>("scan_covers", { onProgress: channel }),
      backend().invoke<FolderSyncLog>("folder_sync_log", { ack: false }),
    ])
      .then(([s, l]) => {
        if (cancelled) return;
        setScan(s);
        setLog(l);
      })
      .catch((e: unknown) => !cancelled && setError(errorText(e)))
      .finally(() => {
        if (!cancelled) {
          setScanning(false);
          setProgress(null);
        }
      });
    return () => {
      cancelled = true;
      void backend().invoke("cancel_cover_scan");
    };
  }, [ipod, version]);

  const rescan = () => setVersion((v) => v + 1);
  const rows = scan?.rows ?? [];
  const shown = rows.filter((r) => inFilter(r, filter));
  const needFix = rows.filter((r) => r.status === "needsFix");
  const waiting = rows.some((r) => r.status === "waiting");

  async function checkLog() {
    setError(null);
    try {
      await backend().invoke<FolderSyncLog>("folder_sync_log", { ack: true });
      setMessage("Read the Folder Sync log of the last run.");
      rescan();
    } catch (e) {
      setError(errorText(e));
    }
  }

  async function mark(row: CoverRow, wrong: boolean) {
    try {
      await backend().invoke("mark_cover", { folder: row.folder, wrong });
      rescan();
    } catch (e) {
      setError(errorText(e));
    }
  }

  async function copyReport() {
    if (!scan || !log) return;
    try {
      const text = await backend().invoke<string>("cover_report", { scan, logText: log });
      await navigator.clipboard.writeText(text);
      setMessage("Report copied. It has only paths on the iPod and no personal data.");
    } catch (e) {
      setError(errorText(e));
    }
  }

  function rowButtons(row: CoverRow) {
    const one = (title: string, ask: Omit<CoverAsk, "albumId">) =>
      setFix({ title, asks: [{ albumId: row.albumId, ...ask }] });
    const compact = "h-8 px-3 text-[12px]";
    switch (row.status) {
      case "needsFix":
        return (
          <Button.Root size="compact" className={compact} onClick={() => one("Fix cover", {})}>
            Fix
          </Button.Root>
        );
      case "rejected":
        return (
          <Button.Root
            size="compact"
            className={compact}
            onClick={() => one("Fix cover", { force: true })}
          >
            {row.profileWritten === "A" || row.profileWritten === "B" ? "Try profile B" : "Fix"}
          </Button.Root>
        );
      case "markedWrong":
        return (
          <>
            <Button.Root
              size="compact"
              className={compact}
              onClick={() => one("Rewrite cover", { rewrite: true })}
            >
              Rewrite
            </Button.Root>
            <Button.Root
              size="compact"
              className={compact}
              onClick={() => one("Fix cover", { force: true, profile: "B" })}
            >
              Try profile B
            </Button.Root>
            <Button.Root size="compact" className={compact} onClick={() => void mark(row, false)}>
              Remove mark
            </Button.Root>
          </>
        );
      case "ok":
      case "notRejected":
        return (
          <>
            <Button.Root
              size="compact"
              className={compact}
              onClick={() => one("Rewrite cover", { rewrite: true })}
            >
              Rewrite
            </Button.Root>
            <Button.Root size="compact" className={compact} onClick={() => void mark(row, true)}>
              Looks wrong on the iPod
            </Button.Root>
          </>
        );
      default:
        return null;
    }
  }

  return (
    <section aria-labelledby="covers-title" className="text-left">
      <div className="mb-4 grid grid-cols-[1fr_auto_1fr] items-center">
        <Button.Root size="compact" className="justify-self-start" onClick={onBack}>
          Back to Device
        </Button.Root>
        <h1
          id="covers-title"
          ref={headingRef}
          tabIndex={-1}
          className="text-[28px] font-light tracking-[-0.03em] outline-none"
        >
          Cover Check
        </h1>
        <div className="flex justify-end gap-2">
          {scanning ? (
            <Button.Root size="compact" onClick={() => void backend().invoke("cancel_cover_scan")}>
              Stop
            </Button.Root>
          ) : (
            <Button.Root size="compact" onClick={rescan}>
              Scan again
            </Button.Root>
          )}
        </div>
      </div>

      <p className="rounded border border-line px-3 py-2 text-[13px] leading-5 text-body">
        {COVER_CHECK_NOTE}
      </p>

      {error && (
        <p role="alert" className="mt-3 text-[13px] text-error">
          {error}
        </p>
      )}
      {message && (
        <p role="status" className="mt-3 text-[13px] text-ink">
          {message}
        </p>
      )}

      <div className="mt-4 flex flex-wrap items-center gap-3">
        <p role="status" className="flex-1 text-[14px] font-medium text-ink">
          {scanning
            ? `Checking covers… ${progress ? `${progress.done} of ${progress.total}` : ""}`
            : scan
              ? `${scan.summary}${scan.cancelled ? " (stopped early)" : ""}`
              : ""}
        </p>
        {log && !log.found && <span className="text-[12px] text-body">{NO_LOG}</span>}
        {waiting && (
          <Button.Root size="compact" onClick={() => void checkLog()}>
            I ran the import, check the log
          </Button.Root>
        )}
        <Button.Root size="compact" disabled={!scan || !log} onClick={() => void copyReport()}>
          Copy report
        </Button.Root>
        <Button.Root
          size="compact"
          intent="primary"
          disabled={needFix.length === 0 || scanning}
          onClick={() =>
            setFix({
              title: `Fix ${needFix.length} cover${needFix.length === 1 ? "" : "s"}`,
              asks: needFix.map((r) => ({ albumId: r.albumId })),
            })
          }
        >
          Fix all that need fixing
        </Button.Root>
      </div>

      <fieldset className="mt-3 flex flex-wrap gap-1.5 border-0 p-0">
        <legend className="sr-only">Show covers</legend>
        {FILTERS.map(([value, label]) => (
          <Button.Root
            key={value}
            size="compact"
            className="h-7 px-2.5 text-[12px]"
            intent={filter === value ? "primary" : "neutral"}
            aria-pressed={filter === value}
            onClick={() => setFilter(value)}
          >
            {label}
          </Button.Root>
        ))}
      </fieldset>

      <ul aria-label="Covers" className="mt-3 divide-y divide-line">
        {shown.map((row) => (
          <li key={row.albumId} className="flex items-start gap-3 py-2.5">
            <AlbumCover source={row.file ? { kind: "file", path: row.file } : null} size={48} />
            <div className="min-w-0 flex-1">
              <div className="flex flex-wrap items-baseline gap-x-2">
                <span className="truncate text-[14px] font-medium text-ink">{row.album}</span>
                <span className={`text-[12px] font-medium ${BADGE[row.status]}`}>
                  {STATUS_TEXT[row.status]}
                </span>
              </div>
              {row.reasons.length > 0 && (
                <p className="text-[12.5px] text-body">{row.reasons.join(", ")}</p>
              )}
              {row.rejected && <p className="text-[12px] text-body">Log: {row.rejected}</p>}
              {row.status === "noCover" && (
                <p className="text-[12.5px] text-body">
                  {row.embeddedArt
                    ? "There is no cover file; Folder Sync may use the art inside the songs."
                    : "There is no cover file, and no art inside the songs was found."}
                </p>
              )}
              {facts(row) && <p className="text-[12px] text-muted">{facts(row)}</p>}
            </div>
            <div className="flex shrink-0 flex-wrap justify-end gap-1.5">{rowButtons(row)}</div>
          </li>
        ))}
      </ul>

      {fix && (
        <CoverFixSheet
          title={fix.title}
          asks={fix.asks}
          onClose={() => setFix(null)}
          onDone={(m) => {
            setFix(null);
            setMessage(m);
            rescan();
          }}
        />
      )}
    </section>
  );
}
