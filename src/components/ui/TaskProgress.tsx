import { etaText, formatBytes, progressLabel } from "../../lib/format";
import type { SyncProgress } from "../../lib/types";
import { Button } from "./Button";
import { ProgressBar } from "./ProgressBar";

interface TaskProgressProps {
  /** What the job is called, for the bar's accessible name. */
  name: string;
  progress: SyncProgress | null;
  /** Replaces the counter, for jobs that say it their own way. */
  label?: string;
  onCancel?: () => void;
  cancelling?: boolean;
  /** Show the bytes under the bar (copying). */
  bytes?: boolean;
}

/**
 * The one indication every long job uses: the counter ("Saving 5 of 22 songs…"), the time left
 * ("about 2 min left", or "Estimating…" at first), a progress bar, the file being worked on and
 * a Cancel button.
 */
export function TaskProgress({
  name,
  progress,
  label,
  onCancel,
  cancelling,
  bytes,
}: TaskProgressProps) {
  const total = progress?.bytesTotal ?? 0;
  const value = total
    ? Math.min(100, ((progress?.bytesDone ?? 0) / total) * 100)
    : progress?.count
      ? (progress.index / progress.count) * 100
      : 0;
  return (
    <div className="py-2 text-left">
      <p role="status" className="text-center text-[13px] text-body">
        <span className="text-ink">{label ?? progressLabel(progress)}</span>
        {progress ? <span> · {etaText(progress.etaSecs)}</span> : null}
      </p>
      <div className="mt-4">
        <ProgressBar label={name} complete={false} value={value} />
      </div>
      <p className="mt-2 truncate font-mono text-[11.5px] text-body">{progress?.file ?? ""}</p>
      {bytes && progress ? (
        <p className="text-[12px] text-body">
          {formatBytes(progress.bytesDone)} of {formatBytes(progress.bytesTotal)}
        </p>
      ) : null}
      {onCancel ? (
        <div className="mt-5 flex justify-center">
          <Button.Root size="compact" disabled={cancelling} onClick={onCancel}>
            {cancelling ? "Cancelling…" : "Cancel"}
          </Button.Root>
        </div>
      ) : null}
    </div>
  );
}
