import { hasWarning } from "../../lib/filters";
import { albumQualityChip } from "../../lib/format";
import type { Album } from "../../lib/types";

/** "FLAC · 16-bit · 44.1 kHz" (always the full quality), and New / Warning / On iPod. */
export function AlbumChips({ album, side }: { album: Album; side: "source" | "ipod" }) {
  const quality = albumQualityChip(album);
  return (
    <>
      {quality.text && (
        <span className="chip chip-format" title={quality.title}>
          {quality.text}
        </span>
      )}
      {hasWarning(album) && <span className="chip chip-warning">Warning</span>}
      {side === "source" && album.status === "new" && !hasWarning(album) && (
        <span className="chip chip-new">New</span>
      )}
      {side === "source" && album.status === "onIpod" && (
        <span className="chip chip-on-ipod">On iPod</span>
      )}
      {side === "source" && album.status === "partial" && (
        <span className="chip chip-on-ipod">
          Partly on iPod ({album.onIpod} of {album.tracks.length} songs)
        </span>
      )}
    </>
  );
}
