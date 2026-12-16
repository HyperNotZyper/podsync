import type { TrackInfo } from "./types";

/** One song an action touches. */
export interface SubjectItem {
  album: string;
  title: string | null;
  fileName: string;
}

export function subjectOf(
  track: Pick<TrackInfo, "title" | "fileName">,
  album: string,
): SubjectItem {
  return { album, title: track.title, fileName: track.fileName };
}

/** The title, or the file name without its extension when the title is missing. */
function nameOf(item: SubjectItem): string {
  const title = item.title?.trim();
  if (title) return title;
  const dot = item.fileName.lastIndexOf(".");
  return dot > 0 ? item.fileName.slice(0, dot) : item.fileName;
}

/**
 * What an action is about: the song title for exactly one song, the album for several songs of
 * one album, "N albums" for several albums. Used by every dialog, summary and message.
 */
export function subjectLabel(items: SubjectItem[]): string {
  if (items.length === 0) return "";
  if (items.length === 1) return nameOf(items[0] as SubjectItem);
  const albums = new Set(items.map((i) => i.album));
  return albums.size === 1 ? (items[0] as SubjectItem).album : `${albums.size} albums`;
}
