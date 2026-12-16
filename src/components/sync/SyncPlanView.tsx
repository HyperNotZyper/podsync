import { formatBytes, plural, shortPath } from "../../lib/format";
import type { SyncPlan } from "../../lib/types";
import { CheckStatusIndicator } from "../ui/CheckList";

/** What a sync will do, album by album: copies, covers, tag changes and skips. */
export function SyncPlanView({ plan }: { plan: SyncPlan }) {
  return (
    <div className="space-y-4">
      {plan.warnings.map((w) => (
        <p key={w} role="alert" className="flex gap-2 text-[13px] text-warning">
          <CheckStatusIndicator status="warning" /> {w}
        </p>
      ))}
      {plan.albums.map((album) => (
        <section
          key={album.albumId}
          className="border-b border-line pb-3 text-[12.5px] last:border-0"
        >
          <h3 className="text-[13px] font-semibold">
            {album.title} <span className="font-normal text-body">· {album.artist}</span>
          </h3>
          <p className="font-mono text-[11.5px] text-body">
            /Music/{album.folder}
            {album.newFolder ? " (new folder)" : " (existing folder)"}
          </p>
          <ul className="mt-1.5 space-y-0.5">
            {album.copies.length > 0 && (
              <li>
                Copy {plural(album.copies.length, "file")} (
                {formatBytes(album.copies.reduce((n, c) => n + c.size, 0))})
              </li>
            )}
            {album.cover && (
              <li>
                {album.cover.replaces ? "Replace" : "Write"} cover.jpg: {album.cover.description}
              </li>
            )}
            {album.copies
              .filter((c) => c.tagChanges.length)
              .map((c) => (
                <li key={c.rel} className="text-focus">
                  Tags of {c.rel.split("/").pop()}: {c.tagChanges.join(", ")}
                </li>
              ))}
            {album.skipped.map((s) => (
              <li key={s.source} className="text-body">
                Skip {s.rel?.split("/").pop() ?? shortPath(s.source).split("/").pop()}: {s.reason}
              </li>
            ))}
            {album.notes.map((n) => (
              <li key={n} className="text-body">
                {n}
              </li>
            ))}
          </ul>
        </section>
      ))}
    </div>
  );
}
