import { backend } from "./backend";
import { plural } from "./format";
import { appendSessionLog } from "./sessionLog";
import { addPendingEdits, getState, recordBackup, runTask, scanIpod, scanSources } from "./store";
import type { TagBackup, TagEdit, TagOutcome } from "./types";

export type Side = "source" | "ipod";
/** "ipod": only the copies on the iPod; "both": also the files in the music folder. */
export type Target = "ipod" | "both";

interface TagChange {
  side: Side;
  paths: string[];
  edit: TagEdit;
  target: Target;
  description: string;
}

async function matches(paths: string[], other: Side): Promise<(string | null)[]> {
  if (!paths.length) return [];
  return backend().invoke<(string | null)[]>("match_tracks_on", { paths, other });
}

/**
 * Applies a tag change to the chosen files. Files are backed up first (one
 * backup, one Undo). Source songs not on the iPod yet keep the change as a
 * pending edit that Sync writes to their copies.
 */
export async function applyTagChange({
  side,
  paths,
  edit,
  target,
  description,
}: TagChange): Promise<string> {
  let write: string[] = [];
  let pending: string[] = [];
  let ipodTouched = side === "ipod";
  if (side === "ipod") {
    write = [...paths];
    if (target === "both") {
      const source = await matches(paths, "source");
      write.push(...source.filter((p): p is string => p !== null));
    }
  } else {
    const onIpod = await matches(paths, "ipod");
    const copies = onIpod.filter((p): p is string => p !== null);
    ipodTouched = copies.length > 0;
    if (target === "both") {
      write = [...paths, ...copies];
    } else {
      write = copies;
      pending = paths.filter((_, i) => onIpod[i] === null);
    }
  }

  const parts: string[] = [];
  let stopped = false;
  if (write.length) {
    const outcome = await runTask(`Saving ${plural(write.length, "song")}`, (channel) =>
      backend().invoke<TagOutcome>("edit_tags", {
        paths: write,
        edit,
        description,
        onProgress: channel,
      }),
    );
    recordBackup(outcome.backup);
    stopped = outcome.cancelled;
    parts.push(outcomeText(outcome));
  }
  if (pending.length) {
    addPendingEdits(pending, edit);
    parts.push(`${plural(pending.length, "copy", "copies")} will get the change when you sync`);
  }
  await refreshAfter(target === "both" || side === "source", ipodTouched);
  const message = `${description}: ${parts.join("; ")}.${stopped ? " Undo puts the changed songs back." : ""}`;
  appendSessionLog(message);
  return message;
}

/** What a run of writes did, including when it was stopped: what changed and what did not. */
export function outcomeText(outcome: TagOutcome): string {
  if (outcome.cancelled) {
    const left = outcome.total - outcome.done;
    return outcome.done > 0
      ? `Stopped: changed ${outcome.done} of ${plural(outcome.total, "song")}; the other ${left} were left as they were`
      : "Stopped before anything was changed";
  }
  return `Changed ${plural(outcome.done, "file")}`;
}

export async function undoLastChange(): Promise<string> {
  const backup = getState().lastBackup;
  if (!backup) throw new Error("Nothing to undo.");
  await backend().invoke<TagBackup>("undo_tags", { id: backup.id });
  recordBackup(null);
  await refreshAfter(true, true);
  return `Undid “${backup.description}”.`;
}

/** Reads again what a write may have changed: the iPod, and the music folder when it was touched. */
export async function refreshAfter(source: boolean, ipod: boolean) {
  const { settings, device } = getState();
  const jobs: Promise<void>[] = [];
  if (source && settings.sourceDirs.length) jobs.push(scanSources(settings.sourceDirs));
  if (ipod && device) jobs.push(scanIpod());
  await Promise.all(jobs);
}

/** The edit that makes tracks one album on the iPod. */
export function mergeEdit(album: string, albumArtist: string): TagEdit {
  return { album, albumArtist, compilation: false };
}
