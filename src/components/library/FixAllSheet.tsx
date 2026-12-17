import React from "react";
import { backend, errorText } from "../../lib/backend";
import { plural } from "../../lib/format";
import { runTask, scanIpod } from "../../lib/store";
import type { Album, BatchPlan, BatchReport, Playable } from "../../lib/types";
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
    <Sheet label="Fix all" onDismiss={onClose}>
      {(close) => (
        <div className="w-[40rem] max-w-full text-left">
          {stage.kind === "planning" && (
            <p role="status" className="py-6 text-center text-[13px] text-body">
              Looking at every album with a warning…
            </p>
          )}
          {stage.kind === "error" && (
            <Screen.Root aria-label="Fix all failed">
              <h2 className="text-[19px] font-medium">Fix all did not work</h2>
              <p role="alert" className="mt-3 text-[13px] text-error">
                {stage.message}
              </p>
              <Screen.Actions>
                <Button.Root size="compact" onClick={close}>
                  Close
                </Button.Root>
              </Screen.Actions>
            </Screen.Root>
          )}
          {stage.kind === "review" && (
            <Screen.Root aria-labelledby="fixall-title" className="text-left">
              <h2
                id="fixall-title"
                className="text-center text-[22px] font-light tracking-[-0.03em]"
              >
                Fix all
              </h2>
              <p className="mt-2 text-[13px] text-body">
                Only the copies on the iPod change; your music folder is not touched. Nothing is
                written before you press the button below. “Remove from iPod” is never part of Fix
                all.
              </p>
              {stage.plan.asksPlayable && (
                <fieldset className="mt-3 space-y-1 border-0 p-0">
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
                  <ul
                    aria-label="Albums to fix"
                    className="mt-3 max-h-64 space-y-2 overflow-auto rounded border border-line px-3 py-2 text-[12.5px] leading-5"
                  >
                    {stage.plan.albums.map((a) => (
                      <li key={a.albumId}>
                        <div className="font-medium text-ink">{a.title}</div>
                        <ul className="ml-3 list-disc">
                          {a.items.map((i) => (
                            <li key={`${i.problem}-${i.option}`}>
                              {i.label}
                              <span className="text-body">
                                {i.undo
                                  ? " · can be undone"
                                  : " · no Undo (the original stays in your music folder)"}
                              </span>
                              {i.preview.length > 0 && (
                                <details className="text-body">
                                  <summary className="cursor-pointer select-none">
                                    {plural(i.preview.length, "change")}
                                  </summary>
                                  <ul className="max-h-24 overflow-auto font-mono text-[11.5px]">
                                    {i.preview.map((line) => (
                                      <li key={line}>{line}</li>
                                    ))}
                                  </ul>
                                </details>
                              )}
                            </li>
                          ))}
                        </ul>
                      </li>
                    ))}
                  </ul>
                  <p className="mt-2 text-[13px] text-ink">{stage.plan.summary}</p>
                </>
              ) : (
                <p className="mt-3 text-[13px] text-ink">{stage.plan.summary}</p>
              )}
              {stage.plan.needsInput.length > 0 && (
                <div className="mt-3">
                  <h3 className="text-[13px] font-semibold text-ink">Needs your input</h3>
                  <ul aria-label="Needs your input" className="mt-1 space-y-1.5 text-[12.5px]">
                    {stage.plan.needsInput.map((n) => {
                      const album = albums.find((a) => a.id === n.albumId);
                      return (
                        <li key={n.albumId} className="flex items-start gap-3">
                          <span className="min-w-0 flex-1">
                            <span className="font-medium text-ink">{n.title}</span>
                            <span className="block text-body">{n.reasons.join(" ")}</span>
                          </span>
                          {album && (
                            <Button.Root
                              size="compact"
                              className="h-8 px-3 text-[12px]"
                              aria-label={`Fix ${n.title}`}
                              onClick={() => {
                                close();
                                onFixAlbum(album);
                              }}
                            >
                              Fix…
                            </Button.Root>
                          )}
                        </li>
                      );
                    })}
                  </ul>
                </div>
              )}
              <Screen.Actions>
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
              </Screen.Actions>
            </Screen.Root>
          )}
        </div>
      )}
    </Sheet>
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
