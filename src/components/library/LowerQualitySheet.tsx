import React from "react";
import { backend, errorText } from "../../lib/backend";
import { formatBytes, plural } from "../../lib/format";
import { runTask, scanIpod } from "../../lib/store";
import type { Album, LowerPlan, LowerReport } from "../../lib/types";
import { Button } from "../ui/Button";
import { Screen } from "../ui/Screen";
import { Sheet } from "../ui/Sheet";

interface LowerQualitySheetProps {
  /** The album on the iPod. */
  album: Album;
  /** The ticked songs; all of them when empty. */
  paths: string[];
  onClose: () => void;
  onDone: (message: string) => void;
}

type Stage =
  { kind: "planning" } | { kind: "review"; plan: LowerPlan } | { kind: "error"; message: string };

/**
 * "Lower quality to save battery": songs above 16-bit or 48 kHz become 16-bit FLAC at 44.1 or
 * 48 kHz. The new files are always built from the originals in the music folder, never from the
 * copy on the iPod. Shows what, how many and the expected size first; nothing changes before
 * "Lower quality".
 */
export function LowerQualitySheet({ album, paths, onClose, onDone }: LowerQualitySheetProps) {
  const [stage, setStage] = React.useState<Stage>({ kind: "planning" });

  React.useEffect(() => {
    let cancelled = false;
    backend()
      .invoke<LowerPlan>("plan_lower_quality", { albumId: album.id, paths })
      .then((plan) => !cancelled && setStage({ kind: "review", plan }))
      .catch((e: unknown) => !cancelled && setStage({ kind: "error", message: errorText(e) }));
    return () => {
      cancelled = true;
    };
  }, [album.id, paths]);

  async function run(plan: LowerPlan, close: () => void) {
    close();
    try {
      const report = await runTask(`Lowering the quality of “${plan.subject}”`, (channel) =>
        backend().invoke<LowerReport>("apply_lower_quality", {
          albumId: album.id,
          paths,
          onProgress: channel,
        }),
      );
      const head = report.cancelled
        ? `Stopped: lowered the quality of ${report.done} of ${plural(report.total, "song")} of “${report.subject}”; the others were left as they were`
        : `Lowered the quality of ${plural(report.done, "song")} of “${report.subject}”`;
      const saved =
        report.bytesBefore > report.bytesAfter && report.bytesAfter > 0
          ? `, ${formatBytes(report.bytesBefore - report.bytesAfter)} smaller`
          : "";
      onDone(`${head}${saved}.${report.errors.length ? ` ${report.errors.join(" ")}` : ""}`);
    } catch (e) {
      onDone(errorText(e));
    } finally {
      await scanIpod();
    }
  }

  return (
    <Sheet label="Lower quality to save battery" onDismiss={onClose}>
      {(close) => (
        <div className="w-[36rem] max-w-full text-left">
          {stage.kind === "planning" && (
            <p role="status" className="py-6 text-center text-[13px] text-body">
              Looking at the originals in your music folder…
            </p>
          )}
          {stage.kind === "error" && (
            <Screen.Root aria-label="Lower quality failed">
              <h2 className="text-[19px] font-medium">Cannot lower the quality</h2>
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
            <Screen.Root aria-labelledby="lower-title" className="text-left">
              <h2 id="lower-title" className="text-center text-[19px] font-medium tracking-tight">
                Lower quality of “{stage.plan.subject}”?
              </h2>
              <p className="mt-2 text-[13px] text-body">
                Above 48 kHz or above 16-bit the iPod has to convert the music while playing, which
                uses more battery. These songs become 16-bit FLAC at 44.1 or 48 kHz. The new files
                are made from your originals in the music folder, which are not changed. The old
                copies on the iPod are replaced only after each new file is checked.
              </p>
              {stage.plan.items.length > 0 ? (
                <>
                  <ul className="mt-3 max-h-48 space-y-0.5 overflow-auto rounded border border-line px-2 py-1 font-mono text-[11.5px] leading-5">
                    {stage.plan.items.map((item) => (
                      <li key={item.ipod}>
                        {item.fileName}: {item.line}
                      </li>
                    ))}
                  </ul>
                  <p className="mt-2 text-[13px] text-ink">{stage.plan.summary}</p>
                </>
              ) : (
                <p className="mt-3 text-[13px] text-ink">There is nothing to lower here.</p>
              )}
              {stage.plan.noOriginal.length > 0 && (
                <p className="mt-2 text-[12.5px] text-warning">
                  Not found in your music folder, so left alone: {stage.plan.noOriginal.join(", ")}.
                  PodSync never rebuilds from the copy on the iPod.
                </p>
              )}
              {stage.plan.alreadyLight.length > 0 && (
                <p className="mt-2 text-[12.5px] text-body">
                  Already light: {plural(stage.plan.alreadyLight.length, "song")}.
                </p>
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
                  Lower quality
                </Button.Root>
              </Screen.Actions>
            </Screen.Root>
          )}
        </div>
      )}
    </Sheet>
  );
}
