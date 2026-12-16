import { hasWarning } from "../../lib/filters";
import { albumQuality } from "../../lib/format";
import type { Album } from "../../lib/types";

/** "FLAC", "24-bit · 96 kHz", and New / Warning / On iPod. */
export function AlbumChips({ album, side }: { album: Album; side: "source" | "ipod" }) {
  const quality = albumQuality(album);
  return (
    <>
      {album.formats.map((format) => (
        <span key={format} className="chip chip-format">
          {format}
        </span>
      ))}
      {quality && <span className="chip chip-quality">{quality}</span>}
      {hasWarning(album) && <span className="chip chip-warning">Warning</span>}
      {side === "source" && album.status === "new" && !hasWarning(album) && (
        <span className="chip chip-new">New</span>
      )}
      {side === "source" && album.status === "onIpod" && (
        <span className="chip chip-on-ipod">On iPod</span>
      )}
      {side === "source" && album.status === "partial" && (
        <span className="chip chip-on-ipod">
          {album.onIpod} of {album.tracks.length} on iPod
        </span>
      )}
    </>
  );
}
