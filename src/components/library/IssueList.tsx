import type { Album } from "../../lib/types";
import { CheckStatusIndicator } from "../ui/CheckList";

export function IssueList({ album }: { album: Album }) {
  if (!album.issues.length) return null;
  const sorted = [...album.issues].sort((a, b) =>
    a.severity === b.severity ? 0 : a.severity === "warning" ? -1 : 1,
  );
  return (
    <ul className="mb-5 space-y-2" aria-label="Problems">
      {sorted.map((issue) => (
        <li key={issue.kind} className="flex gap-2.5 text-[13px] leading-5">
          <CheckStatusIndicator status={issue.severity === "warning" ? "warning" : "info"} />
          <span>
            {issue.message}
            {issue.tracks.length > 0 && issue.kind !== "split" && (
              <span className="text-body">
                {" "}
                (
                {issue.tracks.length === album.tracks.length
                  ? "all songs"
                  : `${issue.tracks.length} of ${album.tracks.length} songs`}
                )
              </span>
            )}
          </span>
        </li>
      ))}
    </ul>
  );
}
