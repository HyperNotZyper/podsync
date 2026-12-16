import { duration, trackQuality, trackTitle } from "../../lib/format";
import { wontPlay } from "../../lib/playback";
import { useApp } from "../../lib/store";
import type { Album, TrackInfo } from "../../lib/types";

interface SongTableProps {
  rows: { album: Album; track: TrackInfo }[];
  selected: Set<string>;
  onToggle: (path: string) => void;
  onToggleAll: (paths: string[], on: boolean) => void;
  onOpenAlbum?: (album: Album, origin: DOMRect) => void;
  showAlbum?: boolean;
  limit?: number;
}

/** "2-" for songs of disc 2 and later; the disc from the file name when the tags lack the track. */
function discPrefix(track: TrackInfo) {
  const disc = track.track ? track.disc : (track.nameDisc ?? track.disc);
  return disc && disc > 1 ? `${disc}-` : "";
}

/** Songs with their tags; the checkboxes choose songs to edit, merge or add. */
export function SongTable({
  rows,
  selected,
  onToggle,
  onToggleAll,
  onOpenAlbum,
  showAlbum = true,
  limit,
}: SongTableProps) {
  const { device } = useApp();
  const shown = limit ? rows.slice(0, limit) : rows;
  const all = shown.length > 0 && shown.every((r) => selected.has(r.track.path));
  return (
    <table className="data-table">
      <thead>
        <tr>
          <th className="w-6">
            <input
              type="checkbox"
              className="app-checkbox"
              aria-label="Select all songs"
              checked={all}
              onChange={(e) =>
                onToggleAll(
                  shown.map((r) => r.track.path),
                  e.target.checked,
                )
              }
            />
          </th>
          <th className="w-8">#</th>
          <th>Title</th>
          <th>Artist</th>
          {showAlbum && <th>Album</th>}
          <th>Album artist</th>
          <th>Comp.</th>
          <th>Quality</th>
          <th className="text-right">Time</th>
        </tr>
      </thead>
      <tbody>
        {shown.map(({ album, track }) => (
          <tr key={track.path} className={selected.has(track.path) ? "bg-accent/8" : undefined}>
            <td>
              <input
                type="checkbox"
                className="app-checkbox mt-0.5"
                aria-label={`Select ${trackTitle(track)}`}
                checked={selected.has(track.path)}
                onChange={() => onToggle(track.path)}
              />
            </td>
            <td
              className={`tabular-nums ${track.track ? "text-muted" : "text-focus"}`}
              title={
                !track.track && track.nameTrack ? "Track number from the file name" : undefined
              }
            >
              {discPrefix(track)}
              {track.track ?? track.nameTrack ?? ""}
            </td>
            <td className="font-medium">{trackTitle(track)}</td>
            <td>{track.artist ?? <span className="text-muted">—</span>}</td>
            {showAlbum && (
              <td>
                {onOpenAlbum ? (
                  <button
                    type="button"
                    className="cursor-pointer text-left hover:underline"
                    onClick={(e) => onOpenAlbum(album, e.currentTarget.getBoundingClientRect())}
                  >
                    {track.album ?? <span className="text-warning">No ALBUM tag</span>}
                  </button>
                ) : (
                  (track.album ?? <span className="text-warning">No ALBUM tag</span>)
                )}
              </td>
            )}
            <td>{track.albumArtist ?? <span className="text-muted">—</span>}</td>
            <td>{track.compilation ? "Yes" : ""}</td>
            <td
              className={
                wontPlay(track, device)
                  ? "whitespace-nowrap text-warning"
                  : "whitespace-nowrap text-body"
              }
              title={
                wontPlay(track, device)
                  ? `Will not play on ${device?.name}: install the ${track.needs} extension with the RepriseOS Installer.`
                  : track.needs
                    ? `Plays with ${track.needs}.rvx`
                    : undefined
              }
            >
              {wontPlay(track, device) && (
                <>
                  <span className="sr-only">Will not play on this iPod. </span>
                  <span aria-hidden="true">⚠ </span>
                </>
              )}
              {trackQuality(track)}
            </td>
            <td className="text-right text-body tabular-nums">{duration(track.durationMs)}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}
