import type { Album, TrackInfo } from "./types";

export type View = "albums" | "artists" | "songs";
export interface StatusOption {
  value: string;
  label: string;
  test: (album: Album) => boolean;
}

export interface Filters {
  tab: string;
  view: View;
  query: string;
  status: string;
  issuesOnly: boolean;
  artist: string | null;
}

export const defaultFilters = (tab: string): Filters => ({
  tab,
  view: "albums",
  query: "",
  status: "all",
  issuesOnly: false,
  artist: null,
});

const norm = (s: string | null | undefined) => (s ?? "").toLocaleLowerCase();

export function albumMatches(album: Album, query: string) {
  const q = norm(query.trim());
  if (!q) return true;
  return (
    norm(album.title).includes(q) ||
    norm(album.artist).includes(q) ||
    album.tracks.some((t) => norm(t.title).includes(q) || norm(t.artist).includes(q))
  );
}

export function trackMatches(track: TrackInfo, query: string) {
  const q = norm(query.trim());
  if (!q) return true;
  return [track.title, track.artist, track.album, track.albumArtist, track.fileName].some((v) =>
    norm(v).includes(q),
  );
}

export function hasWarning(album: Album) {
  return album.issues.some((i) => i.severity === "warning");
}

/** Albums for a list, after tab, sidebar filter, artist, search and "issues only". */
export function filterAlbums(
  albums: Album[],
  f: Filters,
  tabFilter: (a: Album) => boolean,
  statusOptions: StatusOption[],
) {
  const status = statusOptions.find((o) => o.value === f.status);
  return albums.filter((album) => {
    if (!tabFilter(album)) return false;
    if (f.issuesOnly && !hasWarning(album)) return false;
    if (status && !status.test(album)) return false;
    if (f.artist && album.artist !== f.artist) return false;
    return albumMatches(album, f.query);
  });
}

export function artistsOf(albums: Album[]) {
  const map = new Map<string, { name: string; albums: number; tracks: number }>();
  for (const a of albums) {
    const entry = map.get(a.artist) ?? { name: a.artist, albums: 0, tracks: 0 };
    entry.albums += 1;
    entry.tracks += a.tracks.length;
    map.set(a.artist, entry);
  }
  return [...map.values()].sort((a, b) => a.name.localeCompare(b.name));
}

export function songsOf(albums: Album[], query: string) {
  return albums
    .flatMap((album) => album.tracks.map((track) => ({ album, track })))
    .filter(({ track }) => trackMatches(track, query));
}
