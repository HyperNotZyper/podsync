import { backend } from "./backend";
import { plural } from "./format";
import { appendSessionLog } from "./sessionLog";
import { addPendingEdits, getState, recordBackup, scanIpod, scanSources } from "./store";
import type { TagBackup, TagEdit } from "./types";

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
  if (write.length) {
    const backup = await backend().invoke<TagBackup>("edit_tags", {
      paths: write,
      edit,
      description,
    });
    recordBackup(backup);
    parts.push(`Changed ${plural(write.length, "file")}`);
  }
  if (pending.length) {
    addPendingEdits(pending, edit);
    parts.push(`${plural(pending.length, "copy", "copies")} will get the change when you sync`);
  }
  await refreshAfter(target === "both" || side === "source", ipodTouched);
  const message = `${description}: ${parts.join("; ")}.`;
  appendSessionLog(message);
  return message;
}

export async function undoLastChange(): Promise<string> {
  const backup = getState().lastBackup;
  if (!backup) throw new Error("Nothing to undo.");
  await backend().invoke<TagBackup>("undo_tags", { id: backup.id });
  recordBackup(null);
  await refreshAfter(true, true);
  return `Undid “${backup.description}”.`;
}

async function refreshAfter(source: boolean, ipod: boolean) {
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
