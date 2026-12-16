import React from "react";
import { backend, backendAvailable } from "./backend";
import type { Album, CoverSource } from "./types";

/** The cover Sync would use, as podsync-core's default_cover. */
export function defaultCover(album: Album): CoverSource | null {
  if (album.coverFile) return { kind: "file", path: album.coverFile };
  const front =
    album.tracks.find((t) => t.pictures.some((p) => p.front)) ??
    album.tracks.find((t) => t.pictures.length > 0);
  return front ? { kind: "track", path: front.path } : null;
}

/** The different embedded covers of an album, one entry each with the first track carrying it. */
export function embeddedCovers(
  album: Album,
): { hash: string; source: CoverSource; count: number }[] {
  const seen = new Map<string, { hash: string; source: CoverSource; count: number }>();
  for (const track of album.tracks) {
    const picture = track.pictures.find((p) => p.front) ?? track.pictures[0];
    if (!picture) continue;
    const hit = seen.get(picture.hash);
    if (hit) hit.count += 1;
    else
      seen.set(picture.hash, {
        hash: picture.hash,
        source: { kind: "track", path: track.path },
        count: 1,
      });
  }
  return [...seen.values()];
}

export function sameCover(a: CoverSource | null, b: CoverSource | null) {
  return a?.kind === b?.kind && a?.path === b?.path;
}

/** Loads a cover preview from Rust as a data URL. */
export function useCoverImage(source: CoverSource | null, size: number, visible = true) {
  const [url, setUrl] = React.useState<string | null>(null);
  const kind = source?.kind;
  const path = source?.path;
  React.useEffect(() => {
    setUrl(null);
    if (!kind || !path || !visible || !backendAvailable()) return;
    let cancelled = false;
    backend()
      .invoke<string | null>("cover_image", { source: { kind, path }, size })
      .then((value) => {
        if (!cancelled) setUrl(value);
      })
      .catch(() => undefined);
    return () => {
      cancelled = true;
    };
  }, [kind, path, size, visible]);
  return url;
}
