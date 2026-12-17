import React from "react";
import { backend, errorText } from "../../lib/backend";
import { plural } from "../../lib/format";
import { albumLabel, groupNeeds } from "../../lib/needs";
import { runTask, scanIpod } from "../../lib/store";
import type { Album, BatchPlan, BatchReport, NeedsInput, Playable } from "../../lib/types";
import { Button } from "../ui/Button";
import { Screen } from "../ui/Screen";
import { Sheet } from "../ui/Sheet";

interface FixAllSheetProps {
  /** Opens the ordinary Fix dialog for an album that needs your input. */
  onFixAlbum: (album: Album) => void;
  albums: Album[];
  onClose: () => void;
  /** The report is there when the batch ran; the result stays on screen with Undo all. */
  onDone: (message: string, report?: BatchReport) => void;
}

type Stage =
  { kind: "planning" } | { kind: "review"; plan: BatchPlan } | { kind: "error"; message: string };

const PLAYABLE: [Playable, string, string][] = [
  [
    "makePlayable",
    "Make it playable",
    "Songs the iPod cannot play are converted to a rate and layout it can play.",
  ],
  [
    "saveBattery",
    "Save battery",
    "16-bit FLAC at 44.1 or 48 kHz, which the iPod plays without converting.",
  ],
];

/** The name of what a batch is about, the same way every dialog says it. */
export function batchSubject(titles: string[]): string {
  return titles.length === 1 ? (titles[0] ?? "") : `${titles.length} albums`;
}

export function batchSummary(report: BatchReport): string {
  const ok = report.results.filter((r) => r.ok).length;
  const failed = report.results.length - ok;
  const parts = [`Fixed ${plural(ok, "album")}`];
  if (failed) parts.push(`${failed} failed`);
  if (report.cancelled) parts.push(`stopped, ${report.notStarted} not started`);
  return `${parts.join(", ")}.`;
}

/**
 * Fix all: one combined preview of what happens to each album, one choice for songs the iPod
 * cannot play, and one confirmation. Albums that need your input are listed apart and are not
 * touched. "Remove from iPod" is never part of it.
 */
export function FixAllSheet({ albums, onFixAlbum, onClose, onDone }: FixAllSheetProps) {
  const [stage, setStage] = React.useState<Stage>({ kind: "planning" });
  const [playable, setPlayable] = React.useState<Playable>("makePlayable");

  React.useEffect(() => {
    let cancelled = false;
    backend()
      .invoke<BatchPlan>("plan_fix_all", { playable })
      .then((plan) => !cancelled && setStage({ kind: "review", plan }))
      .catch((e: unknown) => !cancelled && setStage({ kind: "error", message: errorText(e) }));
    return () => {
      cancelled = true;
    };
  }, [playable]);

  async function run(plan: BatchPlan, close: () => void) {
    close();
    const subject = batchSubject(plan.albums.map((a) => a.title));
    try {
      const report = await runTask(`Fixing ${subject}`, (channel) =>
        backend().invoke<BatchReport>("apply_fix_all", {
          albumIds: plan.albums.map((a) => a.albumId),
          playable,
          onProgress: channel,
        }),
      );
      onDone(batchSummary(report), report);
    } catch (e) {
      onDone(errorText(e));
    } finally {
      await scanIpod();
    }
  }

  return (
    <Sheet label="Fix all" onDismiss={onClose} fixed>
      {(close) => (
        <>
          {stage.kind === "planning" && (
            <p role="status" className="px-8 py-10 text-center text-[13px] text-body">
              Looking at every album with a warning…
            </p>
          )}
          {stage.kind === "error" && (
            <div className="px-8 py-8">
              <h2 className="text-[19px] font-medium">Fix all did not work</h2>
              <p role="alert" className="mt-3 text-[13px] text-error">
                {stage.message}
              </p>
              <div className="mt-6 flex justify-end">
                <Button.Root size="compact" onClick={close}>
                  Close
                </Button.Root>
              </div>
            </div>
          )}
          {stage.kind === "review" && (
            <>
              <header className="shrink-0 px-8 pt-7 pr-16 pb-3 text-left">
                <h2
                  id="fixall-title"
                  className="text-[22px] leading-tight font-light tracking-[-0.03em]"
                >
                  Fix all
                </h2>
                <p className="mt-1 text-[12.5px] text-body">
                  Only the copies on the iPod change; your music folder is not touched. Nothing is
                  written before you press the button below. “Remove from iPod” is never part of Fix
                  all.
                </p>
              </header>
              <div className="min-h-0 flex-1 overflow-y-auto border-y border-line px-8 py-3 text-left">
                {stage.plan.asksPlayable && (
                  <fieldset className="mb-3 space-y-1 border-0 p-0">
                    <legend className="text-[13px] font-medium">
                      For songs the iPod cannot play, in every album
                    </legend>
                    {PLAYABLE.map(([value, label, why]) => (
                      <label
                        key={value}
                        className="flex cursor-pointer items-start gap-2 text-[13px]"
                      >
                        <input
                          type="radio"
                          name="fixall-playable"
                          className="app-checkbox mt-0.5"
                          checked={playable === value}
                          onChange={() => setPlayable(value)}
                        />
                        <span>
                          {label}
                          <span className="block text-[12px] text-body">{why}</span>
                        </span>
                      </label>
                    ))}
                  </fieldset>
                )}
                {stage.plan.albums.length > 0 ? (
                  <>
                    <ul aria-label="Albums to fix" className="divide-y divide-line text-[12.5px]">
                      {stage.plan.albums.map((a) => (
                        <li key={a.albumId} className="py-1.5">
                          <details>
                            <summary className="flex cursor-pointer items-baseline gap-2 select-none">
                              <span className="min-w-0 flex-1 truncate">
                                <span className="font-medium text-ink">{a.title}</span>
                                {folderOf(albums, a.albumId) && (
                                  <span className="text-muted">
                                    {" "}
                                    · /Music/{folderOf(albums, a.albumId)}
                                  </span>
                                )}
                              </span>
                              <span className="shrink-0 text-body">
                                {plural(a.items.length, "fix", "fixes")}
                              </span>
                            </summary>
                            <ul className="mt-1 ml-4 list-disc">
                              {a.items.map((i) => (
                                <li key={`${i.problem}-${i.option}`}>
                                  {i.label}
                                  <span className="text-body">
                                    {i.undo
                                      ? " · can be undone"
                                      : " · no Undo (the original stays in your music folder)"}
                                  </span>
                                  {i.preview.length > 0 && (
                                    <ul className="max-h-24 overflow-auto font-mono text-[11.5px] text-body">
                                      {i.preview.map((line) => (
                                        <li key={line}>{line}</li>
                                      ))}
                                    </ul>
                                  )}
                                </li>
                              ))}
                            </ul>
                          </details>
                        </li>
                      ))}
                    </ul>
                    <p className="mt-2 text-[13px] text-ink">{stage.plan.summary}</p>
                  </>
                ) : (
                  <p className="text-[13px] text-ink">{stage.plan.summary}</p>
                )}
                {stage.plan.needsInput.length > 0 && (
                  <NeedsInputList
                    needs={stage.plan.needsInput}
                    albums={albums}
                    onFix={(album) => {
                      close();
                      onFixAlbum(album);
                    }}
                  />
                )}
              </div>
              <footer className="flex shrink-0 justify-end gap-3 px-8 py-4">
                <Button.Root size="compact" onClick={close}>
                  Cancel
                </Button.Root>
                <Button.Root
                  size="compact"
                  intent="primary"
                  disabled={stage.plan.albums.length === 0}
                  onClick={() => void run(stage.plan, close)}
                >
                  Fix all ({plural(stage.plan.albums.length, "album")})
                </Button.Root>
              </footer>
            </>
          )}
        </>
      )}
    </Sheet>
  );
}

function folderOf(albums: Album[], id: string): string | null {
  const folder = albums.find((a) => a.id === id)?.folder;
  return folder ? folder : null;
}

/** Albums PodSync leaves to you, equal problems grouped under one heading with a count. */
function NeedsInputList({
  needs,
  albums,
  onFix,
}: {
  needs: NeedsInput[];
  albums: Album[];
  onFix: (album: Album) => void;
}) {
  const groups = groupNeeds(needs);
  return (
    <div className="mt-4">
      <h3 className="text-[13px] font-semibold text-ink">Needs your input</h3>
      <ul aria-label="Needs your input" className="mt-1 space-y-1 text-[12.5px]">
        {groups.map((g) => (
          <li key={`${g.id}-${g.heading}`}>
            <details>
              <summary className="cursor-pointer select-none text-ink">{g.heading}</summary>
              {g.note && <p className="mt-1 text-body">{g.note}</p>}
              <ul className="mt-1 divide-y divide-line">
                {g.albums.map((a) => {
                  const album = albums.find((x) => x.id === a.albumId);
                  return (
                    <li key={a.albumId} className="flex items-center gap-3 py-1">
                      <span className="min-w-0 flex-1 truncate">{albumLabel(a)}</span>
                      {album && (
                        <Button.Root
                          size="compact"
                          className="h-7 px-3 text-[12px]"
                          aria-label={`Fix ${albumLabel(a)}`}
                          onClick={() => onFix(album)}
                        >
                          Fix…
                        </Button.Root>
                      )}
                    </li>
                  );
                })}
              </ul>
            </details>
          </li>
        ))}
      </ul>
    </div>
  );
}

/** What worked and what did not, with Undo all for the albums that had an Undo. */
export function FixAllResult({
  report,
  onClose,
  onDone,
}: {
  report: BatchReport;
  onClose: () => void;
  onDone: (message: string) => void;
}) {
  const [undone, setUndone] = React.useState(false);
  async function undo() {
    try {
      const out = await backend().invoke<{ undone: number; errors: string[] }>("undo_many", {
        ids: report.backups,
      });
      setUndone(true);
      onDone(
        out.errors.length
          ? `Undid ${plural(out.undone, "album")}; ${out.errors.join(" ")}`
          : `Undid ${plural(out.undone, "album")}.`,
      );
      await scanIpod();
    } catch (e) {
      onDone(errorText(e));
    }
  }
  return (
    <Sheet label="Fix all result" onDismiss={onClose}>
      {(close) => (
        <ResultBody report={report} undone={undone} onUndo={() => void undo()} onClose={close} />
      )}
    </Sheet>
  );
}

function ResultBody({
  report,
  undone,
  onUndo,
  onClose,
}: {
  report: BatchReport;
  undone: boolean;
  onUndo: () => void;
  onClose: () => void;
}) {
  return (
    <Screen.Root aria-labelledby="fixall-done">
      <h2 id="fixall-done" className="text-[22px] font-light tracking-[-0.03em] text-ink">
        {undone ? "Undone" : batchSummary(report)}
      </h2>
      <ul aria-label="Results" className="mx-auto mt-3 max-w-md space-y-1 text-left text-[13px]">
        {report.results.map((r) => (
          <li key={r.albumId} className={r.ok ? "text-body" : "text-error"}>
            {r.ok ? "✓" : "✗"} {r.title}: {r.summary}
          </li>
        ))}
        {report.notStarted > 0 && (
          <li className="text-warning">– {plural(report.notStarted, "album")} left as they were</li>
        )}
      </ul>
      <Screen.Actions>
        {report.backups.length > 0 && !undone && (
          <Button.Root size="compact" onClick={onUndo}>
            Undo all
          </Button.Root>
        )}
        <Button.Root size="compact" intent="primary" onClick={onClose}>
          Done
        </Button.Root>
      </Screen.Actions>
      {report.backups.length > 0 && !undone && (
        <p className="mt-2 text-center text-[12px] text-body">
          Undo all puts back the {plural(report.backups.length, "album")} that had an Undo.
          Conversions have none: the originals stay in your music folder.
        </p>
      )}
    </Screen.Root>
  );
}
