import React from "react";
import { backend, errorText } from "../../lib/backend";
import { formatBytes, plural } from "../../lib/format";
import { appendSessionLog } from "../../lib/sessionLog";
import {
  clearPendingEdits,
  clearSelected,
  ejectIpod,
  getState,
  scanIpod,
  setConvertSettings,
  setCoverOptions,
  useApp,
} from "../../lib/store";
import type { SyncPlan, SyncProgress, SyncReport, UnplayableChoice } from "../../lib/types";
import { EjectPanel } from "../device/EjectPanel";
import { Button } from "../ui/Button";
import { CheckStatusIndicator } from "../ui/CheckList";
import { ProgressBar } from "../ui/ProgressBar";
import { Sheet } from "../ui/Sheet";
import { SyncPlanView } from "./SyncPlanView";
import { UnplayableSheet } from "./UnplayableSheet";

type Stage =
  | { kind: "planning" }
  | { kind: "decision"; plan: SyncPlan }
  | { kind: "preview"; plan: SyncPlan }
  | { kind: "running"; plan: SyncPlan; progress: SyncProgress | null; cancelling: boolean }
  | { kind: "done"; report: SyncReport }
  | { kind: "error"; message: string };

const phases: Record<SyncProgress["phase"], string> = {
  copy: "Copying",
  convert: "Converting",
  verify: "Checking",
  cover: "Writing cover",
  tags: "Changing tags",
  done: "Finishing",
};

/**
 * Preview → progress → summary. Nothing is written before "Sync", except when `auto` is set: the
 * "sync automatically when the iPod is plugged in" choice, which runs the preview as it is and
 * can eject afterwards.
 */
export function SyncSheet({
  albumIds,
  onClose,
  auto,
}: {
  albumIds: string[];
  onClose: () => void;
  auto?: { eject: boolean };
}) {
  const { device, options: stored } = useApp();
  // A choice made in the warning without "Remember my choice" counts for this sync only.
  const [choice, setChoice] = React.useState<UnplayableChoice | null>(null);
  const options = React.useMemo(
    () => ({ ...stored, unplayable: stored.unplayable ?? choice }),
    [stored, choice],
  );
  const [stage, setStage] = React.useState<Stage>({ kind: "planning" });
  const root = device?.root;
  const stageRef = React.useRef(stage.kind);
  stageRef.current = stage.kind;
  // The effect below must not re-plan when these change, so it reads them through refs.
  const autoRef = React.useRef(auto);
  autoRef.current = auto;
  const runRef = React.useRef<(plan: SyncPlan) => Promise<void>>(async () => undefined);

  // Re-plan when the cover options change, but never after Sync started.
  React.useEffect(() => {
    const kind = stageRef.current;
    if (!root || (kind !== "planning" && kind !== "preview" && kind !== "decision")) return;
    let cancelled = false;
    setStage({ kind: "planning" });
    backend()
      .invoke<SyncPlan>("plan_sync", { root, albumIds, options })
      .then((plan) => {
        if (cancelled) return;
        if (plan.needsDecision) {
          setStage({ kind: "decision", plan });
          return;
        }
        setStage({ kind: "preview", plan });
        // Automatic sync only goes ahead when there is something to copy and room for it.
        if (autoRef.current && plan.enoughSpace && plan.copyCount + plan.coverCount > 0) {
          void runRef.current(plan);
        }
      })
      .catch((e: unknown) => !cancelled && setStage({ kind: "error", message: errorText(e) }));
    return () => {
      cancelled = true;
    };
  }, [root, albumIds, options]);

  async function run(plan: SyncPlan) {
    const channel = backend().createChannel<SyncProgress>();
    channel.onmessage = (progress) =>
      setStage((s) => (s.kind === "running" ? { ...s, progress } : s));
    setStage({ kind: "running", plan, progress: null, cancelling: false });
    try {
      const report = await backend().invoke<SyncReport>("run_sync", { onProgress: channel });
      setStage({ kind: "done", report });
      const copied = plan.albums.flatMap((a) => a.copies.map((c) => c.source));
      clearPendingEdits(copied);
      if (!report.cancelled) clearSelected();
      if (getState().device) await scanIpod();
      const clean = !report.cancelled && report.failed.length + report.mismatched.length === 0;
      if (autoRef.current?.eject && clean && getState().device) {
        // A failed eject is not a failed sync: the summary still offers "Eject safely".
        await ejectIpod().catch((e: unknown) =>
          appendSessionLog(`Automatic eject failed: ${errorText(e)}`),
        );
      }
    } catch (e) {
      setStage({ kind: "error", message: errorText(e) });
    }
  }

  runRef.current = run;
  const running = stage.kind === "running";
  return (
    <Sheet label="Sync" onDismiss={running ? undefined : onClose}>
      {(close) => (
        <div className="w-[36rem] max-w-full text-left">
          {stage.kind === "planning" && (
            <p
              role="status"
              className="flex items-center justify-center gap-2 py-6 text-[13px] text-body"
            >
              <CheckStatusIndicator status="checking" /> Preparing the preview…
            </p>
          )}
          {stage.kind === "error" && (
            <>
              <h2 className="text-center text-[19px] font-medium">Sync not possible</h2>
              <p role="alert" className="mt-3 text-center text-[13px] text-error">
                {stage.message}
              </p>
              <div className="mt-6 flex justify-center">
                <Button.Root size="compact" onClick={close}>
                  Close
                </Button.Root>
              </div>
            </>
          )}
          {stage.kind === "decision" && (
            <UnplayableSheet
              plan={stage.plan}
              onCancel={close}
              onChoose={(picked, remember) => {
                if (remember) void setConvertSettings({ convertChoice: picked });
                else setChoice(picked);
              }}
            />
          )}
          {stage.kind === "preview" && (
            <Preview plan={stage.plan} onCancel={close} onSync={() => void run(stage.plan)} />
          )}
          {stage.kind === "running" && (
            <div className="py-2">
              <h2 className="text-center text-[19px] font-medium">Syncing</h2>
              <p className="mt-1 text-center text-[13px] text-body">
                {progressText(stage.progress)}
              </p>
              <div className="mt-5">
                <ProgressBar
                  label="Sync progress"
                  complete={false}
                  value={
                    stage.progress?.bytesTotal
                      ? (stage.progress.bytesDone / stage.progress.bytesTotal) * 100
                      : 0
                  }
                />
              </div>
              <p className="mt-2 truncate font-mono text-[11.5px] text-body">
                {stage.progress?.file ?? ""}
              </p>
              <p className="text-[12px] text-body">
                {stage.progress
                  ? `${formatBytes(stage.progress.bytesDone)} of ${formatBytes(stage.progress.bytesTotal)}`
                  : ""}
              </p>
              <div className="mt-5 flex justify-center">
                <Button.Root
                  size="compact"
                  disabled={stage.cancelling}
                  onClick={() => {
                    setStage({ ...stage, cancelling: true });
                    void backend().invoke("cancel_sync");
                  }}
                >
                  {stage.cancelling ? "Cancelling…" : "Cancel"}
                </Button.Root>
              </div>
            </div>
          )}
          {stage.kind === "done" && <Summary report={stage.report} onDone={close} />}
        </div>
      )}
    </Sheet>
  );
}

function progressText(progress: SyncProgress | null): string {
  if (!progress) return "Starting…";
  if (progress.phase === "convert") {
    return `Converting ${progress.convertIndex ?? 1} of ${progress.convertCount ?? 1}`;
  }
  const counted = progress.phase === "copy" || progress.phase === "verify";
  return `${phases[progress.phase]} ${counted ? `${progress.index + 1} of ${progress.count}` : ""}`;
}

function Preview({
  plan,
  onCancel,
  onSync,
}: {
  plan: SyncPlan;
  onCancel: () => void;
  onSync: () => void;
}) {
  const { options } = useApp();
  const nothing = plan.copyCount === 0 && plan.coverCount === 0;
  return (
    <>
      <h2 className="text-center text-[19px] font-medium tracking-tight">Ready to sync</h2>
      <p className="mt-1 text-center text-[13px] text-body">
        {plural(plan.copyCount, "file")} · {formatBytes(plan.bytes)}
        {plan.convertCount
          ? ` (${plural(plan.convertCount, "converted copy", "converted copies")}, size estimated)`
          : ""}{" "}
        · {plural(plan.coverCount, "cover")}
        {plan.tagChangeCount ? ` · ${plural(plan.tagChangeCount, "tag change")}` : ""}
        {plan.skipCount ? ` · ${plan.skipCount} skipped` : ""} · {formatBytes(plan.free)} free
      </p>
      <div className="app-well mt-4 max-h-[46vh] overflow-auto px-4 py-3">
        <SyncPlanView plan={plan} />
      </div>
      <div className="mt-4 space-y-1.5 text-[13px]">
        <label className="flex cursor-pointer items-center gap-2">
          <input
            type="checkbox"
            className="app-checkbox"
            checked={options.writeCovers}
            onChange={(e) => void setCoverOptions({ writeCovers: e.target.checked })}
          />
          Write cover.jpg (320×320 baseline JPEG) into each album folder
        </label>
        <label className="flex cursor-pointer items-center gap-2">
          <input
            type="checkbox"
            className="app-checkbox"
            disabled={!options.writeCovers}
            checked={options.overwriteCovers}
            onChange={(e) => void setCoverOptions({ overwriteCovers: e.target.checked })}
          />
          Replace a cover.jpg that is already on the iPod
        </label>
      </div>
      <p className="mt-3 text-[12px] text-body">
        Existing files are never overwritten; each copy is checked against the original.
      </p>
      <div className="mt-5 flex justify-center gap-3">
        <Button.Root size="compact" onClick={onCancel}>
          Cancel
        </Button.Root>
        <Button.Root
          size="compact"
          intent="primary"
          disabled={!plan.enoughSpace || nothing}
          onClick={onSync}
        >
          Sync
        </Button.Root>
      </div>
    </>
  );
}

function Summary({ report, onDone }: { report: SyncReport; onDone: () => void }) {
  const problems = report.failed.length + report.mismatched.length;
  const lines: [string, string, "ok" | "warning" | "info"][] = [
    [
      "Copied and verified",
      `${report.verified} of ${report.copied} (${formatBytes(report.bytes)})`,
      report.verified === report.copied ? "ok" : "warning",
    ],
    ...(report.converted
      ? ([["Converted for the iPod", String(report.converted), "ok"]] as [
          string,
          string,
          "ok" | "warning" | "info",
        ][])
      : []),
    ["Covers written", String(report.covers), "ok"],
    ["Skipped", String(report.skipped.length), "info"],
  ];
  if (report.tagEdits) lines.push(["Tags changed on the iPod", String(report.tagEdits), "ok"]);
  if (problems) lines.push(["Problems", String(problems), "warning"]);
  return (
    <>
      <h2 className="text-center text-[19px] font-medium tracking-tight">
        {report.cancelled ? "Sync cancelled" : "Sync finished"}
      </h2>
      <p className="mt-1 text-center text-[13px] text-body">
        {report.cancelled
          ? "PodSync stopped and removed the file it was writing. Everything copied before is complete."
          : "Eject the iPod so Folder Sync imports the new music."}
      </p>
      <ul className="mt-4 divide-y divide-line border-y border-line text-[13px]">
        {lines.map(([label, value, status]) => (
          <li key={label} className="flex items-center gap-3 px-2 py-2">
            <CheckStatusIndicator status={status} />
            <span className="flex-1">{label}</span>
            <span className="text-body">{value}</span>
          </li>
        ))}
      </ul>
      {problems > 0 && (
        <ul className="mt-3 max-h-32 overflow-auto font-mono text-[11.5px] text-error">
          {[...report.failed, ...report.mismatched].map((f) => (
            <li key={f.rel}>
              {f.rel}: {f.error}
            </li>
          ))}
        </ul>
      )}
      <div className="mt-6 flex flex-col items-center gap-4">
        <EjectPanel compact />
        <Button.Root size="compact" onClick={onDone}>
          Done
        </Button.Root>
      </div>
    </>
  );
}
