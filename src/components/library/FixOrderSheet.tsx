import { backend, errorText } from "../../lib/backend";
import { plural } from "../../lib/format";
import { recordBackup, runTask, scanIpod } from "../../lib/store";
import { subjectLabel, subjectOf } from "../../lib/subject";
import { outcomeText } from "../../lib/tagActions";
import type { Album, TagOutcome } from "../../lib/types";
import { ConfirmSheet } from "../ui/ConfirmSheet";

/**
 * "Fix track order" for an album on the iPod: the track numbers come from the file names. Shows
 * what changes and asks first; the old tags are backed up and the change can be undone.
 */
export function FixOrderSheet({
  album,
  onClose,
  onDone,
}: {
  album: Album;
  onClose: () => void;
  onDone: (message: string) => void;
}) {
  const numbers = album.order?.state === "fromNames" ? album.order.numbers : [];
  const changes = numbers.filter((n) => {
    const track = album.tracks.find((t) => t.path === n.path);
    return track?.track !== n.track || (n.disc !== null && track?.disc !== n.disc);
  });
  const subject =
    subjectLabel(
      album.tracks
        .filter((t) => changes.some((n) => n.path === t.path))
        .map((t) => subjectOf(t, album.title)),
    ) || album.title;
  return (
    <ConfirmSheet
      title="Fix track order?"
      confirmLabel="Fix track order"
      message={
        <div className="space-y-2">
          <p>
            Write the track numbers of {plural(changes.length, "song")} of “{subject}” from their
            file names. The old tags are backed up first and you can undo this.
          </p>
          <ul className="max-h-44 overflow-auto rounded-md border border-line px-3 py-2 font-mono text-[11.5px] leading-5">
            {changes.map((n) => (
              <li key={n.path}>
                {n.fileName}: Track number from file name: {n.from} →{" "}
                {n.disc === null ? n.track : `disc ${n.disc}, track ${n.track}`}
              </li>
            ))}
          </ul>
        </div>
      }
      onConfirm={async () => {
        try {
          const outcome = await runTask(`Saving ${plural(changes.length, "song")}`, (channel) =>
            backend().invoke<TagOutcome>("fix_track_order", {
              albumId: album.id,
              onProgress: channel,
            }),
          );
          recordBackup(outcome.backup);
          onDone(
            outcome.cancelled
              ? `Track order: ${outcomeText(outcome)}. Undo puts the changed songs back.`
              : `Wrote track numbers for ${plural(outcome.done, "song")}. You can undo it.`,
          );
        } catch (e) {
          onDone(errorText(e));
        }
        await scanIpod();
      }}
      onClose={onClose}
    />
  );
}
