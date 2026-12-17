import { plural } from "./format";
import type { NeedsInput } from "./types";

export interface NeedGroup {
  id: string;
  /** "6 albums have no ALBUM tag" */
  heading: string;
  /** What to do, said once for the group. */
  note: string | null;
  albums: { albumId: string; title: string; folder: string | null }[];
}

function heading(id: string, title: string, n: number): string {
  const albums = plural(n, "album");
  const have = n === 1 ? "has" : "have";
  if (id === "other-NoAlbum") return `${albums} ${have} no ALBUM tag`;
  if (id === "track-numbers") {
    return `${albums} ${n === 1 ? "needs" : "need"} track numbers PodSync cannot work out`;
  }
  if (id === "mixed-covers") return `${albums} ${have} songs with different covers`;
  return `${albums}: ${title}`;
}

/** Equal problems of several albums, one group each with a count and the albums under it. */
export function groupNeeds(needs: NeedsInput[]): NeedGroup[] {
  const groups = new Map<string, NeedGroup & { title: string }>();
  for (const n of needs) {
    for (const p of n.problems) {
      const key = `${p.id}|${p.title}`;
      let group = groups.get(key);
      if (!group) {
        group = { id: p.id, title: p.title, heading: "", note: p.note, albums: [] };
        groups.set(key, group);
      }
      group.albums.push({ albumId: n.albumId, title: n.title, folder: n.folder });
    }
  }
  return [...groups.values()].map(({ title, ...g }) => ({
    ...g,
    heading: heading(g.id, title, g.albums.length),
  }));
}

/** "Unknown Album · /Music/Cover 440": the folder tells apart albums with the same or no name. */
export function albumLabel(a: { title: string; folder: string | null }): string {
  return a.folder ? `${a.title} · /Music/${a.folder}` : a.title;
}
