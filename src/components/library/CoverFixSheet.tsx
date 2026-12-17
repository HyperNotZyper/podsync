import React from "react";
import { backend, errorText } from "../../lib/backend";
import { AFTER_COVER_CHANGE, PROFILE_TEXT } from "../../lib/coverText";
import { plural } from "../../lib/format";
import { recordBackup, runTask, scanIpod } from "../../lib/store";
import type { CoverAsk, CoverPlan, CoverReport } from "../../lib/types";
import { Button } from "../ui/Button";
import { Screen } from "../ui/Screen";
import { Sheet } from "../ui/Sheet";

interface CoverFixSheetProps {
  title: string;
  /** Keep this array the same between renders; it starts a new plan when it changes. */
  asks: CoverAsk[];
  onClose: () => void;
  /** Called with what happened, once the covers are written (or stopped). */
  onDone: (message: string) => void;
}

type Stage =
  { kind: "planning" } | { kind: "review"; plan: CoverPlan } | { kind: "error"; message: string };

/**
 * Fix covers and Rewrite cover: shows what is written, from which picture and what is replaced,
 * before anything changes. The old cover goes to the Undo store; music files are never touched.
 */
export function CoverFixSheet({ title, asks, onClose, onDone }: CoverFixSheetProps) {
  const [stage, setStage] = React.useState<Stage>({ kind: "planning" });

  React.useEffect(() => {
    let cancelled = false;
    backend()
      .invoke<CoverPlan>("plan_cover_fixes", { asks })
      .then((plan) => !cancelled && setStage({ kind: "review", plan }))
      .catch((e: unknown) => !cancelled && setStage({ kind: "error", message: errorText(e) }));
    return () => {
      cancelled = true;
    };
  }, [asks]);

  async function run(plan: CoverPlan, close: () => void) {
    close();
    const subject =
      plan.items.length === 1 ? (plan.items[0]?.album ?? "") : `${plan.items.length} albums`;
    try {
      const report = await runTask(`Fixing the cover of “${subject}”`, (channel) =>
        backend().invoke<CoverReport>("apply_cover_fixes", { asks, onProgress: channel }),
      );
      recordBackup(report.backup);
      const head = report.cancelled
        ? `Stopped: wrote ${report.done} of ${plural(report.total, "cover")}; the others were left as they were`
        : `Wrote ${plural(report.done, "cover")} for “${subject}”`;
      const errors = report.errors.length ? ` ${report.errors.join(" ")}` : "";
      onDone(
        report.done > 0
          ? `${head}. The old covers are kept: use Undo to put them back.${errors} ${AFTER_COVER_CHANGE}`
          : `${head}.${errors}`,
      );
    } catch (e) {
      onDone(errorText(e));
    } finally {
      await scanIpod();
    }
  }

  return (
    <Sheet label={title} onDismiss={onClose}>
      {(close) => (
        <div className="w-[38rem] max-w-full text-left">
          {stage.kind === "planning" && (
            <p role="status" className="py-6 text-center text-[13px] text-body">
              Looking at the covers…
            </p>
          )}
          {stage.kind === "error" && (
            <Screen.Root aria-label="Cover fix failed">
              <h2 className="text-[19px] font-medium">Cannot fix the covers</h2>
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
            <Screen.Root aria-labelledby="cover-fix-title" className="text-left">
              <h2
                id="cover-fix-title"
                className="text-center text-[19px] font-medium tracking-tight"
              >
                {title}
              </h2>
              <p className="mt-2 text-[13px] text-body">
                The iPod only shows a cover that is a baseline JPEG of exactly 320×320 pixels with
                4:2:0 chroma. The new cover is made from the original picture, never from a copy
                that was already shrunk. The old cover is kept so you can undo this; your music
                folder is not changed.
              </p>
              {stage.plan.items.length > 0 ? (
                <ul
                  aria-label="Covers to write"
                  className="mt-3 max-h-64 space-y-2 overflow-auto rounded border border-line px-3 py-2 text-[12.5px] leading-5"
                >
                  {stage.plan.items.map((item) => (
                    <li key={item.albumId}>
                      <div className="font-medium text-ink">{item.album}</div>
                      <div className="text-body">
                        {item.rewrite ? "Write the same safe file again" : "Write"} {item.rel}
                        {item.replaces ? ` (replaces ${item.replaces})` : ""}
                      </div>
                      {item.reasons.length > 0 && (
                        <div className="text-body">Why: {item.reasons.join(", ")}</div>
                      )}
                      <div className="text-body">From: {item.source}</div>
                      <div className="text-body">
                        {item.rewrite
                          ? "A new modification time is the only change; this is an attempt, it may not change what the iPod does."
                          : `${item.change}; ${PROFILE_TEXT[item.profile]}`}
                      </div>
                      {item.profile === "B" && !item.rewrite && (
                        <div className="text-warning">
                          Profile A was already tried for this cover, so this uses profile B.
                        </div>
                      )}
                    </li>
                  ))}
                </ul>
              ) : (
                <p className="mt-3 text-[13px] text-ink">There is nothing to write here.</p>
              )}
              {stage.plan.skipped.length > 0 && (
                <ul className="mt-2 text-[12.5px] text-warning">
                  {stage.plan.skipped.map((line) => (
                    <li key={line}>{line}</li>
                  ))}
                </ul>
              )}
              <Screen.Actions>
                <Button.Root size="compact" onClick={close}>
                  Cancel
                </Button.Root>
                <Button.Root
                  size="compact"
                  intent="primary"
                  disabled={stage.plan.items.length === 0}
                  onClick={() => void run(stage.plan, close)}
                >
                  {stage.plan.items.length === 1 ? "Write cover" : "Write covers"}
                </Button.Root>
              </Screen.Actions>
            </Screen.Root>
          )}
        </div>
      )}
    </Sheet>
  );
}
