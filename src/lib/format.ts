import type { Album, SyncProgress, TrackInfo } from "./types";

/** "1.2 GB" in decimal units, like file managers on Linux. */
export function formatBytes(bytes: number): string {
  const units = ["B", "KB", "MB", "GB", "TB"];
  let value = bytes;
  let unit = 0;
  while (value >= 1000 && unit < units.length - 1) {
    value /= 1000;
    unit += 1;
  }
  if (unit === 0) return `${bytes} B`;
  return `${value.toLocaleString("en-US", { maximumFractionDigits: 1 })} ${units[unit]}`;
}

export function plural(n: number, one: string, many = `${one}s`): string {
  return `${n.toLocaleString("en-US")} ${n === 1 ? one : many}`;
}

/** "44.1" or "96". */
export function khz(rate: number): string {
  const value = rate / 1000;
  return Number.isInteger(value) ? String(value) : value.toFixed(1);
}

const lossy = new Set(["MP3", "AAC", "Opus", "Vorbis", "Speex"]);

/**
 * What a song is, always with its quality: "FLAC · 16-bit · 44.1 kHz" for lossless formats and
 * "MP3 · 320 kbps" for lossy ones. What the file does not say is left out; the format never is.
 */
export function trackQuality(
  track: Pick<TrackInfo, "format" | "bitDepth" | "sampleRate" | "bitrate">,
): string {
  const format = track.format || "Audio";
  const parts = [format];
  if (lossy.has(format)) {
    if (track.bitrate && track.bitrate > 0) parts.push(`${track.bitrate} kbps`);
    else if (track.sampleRate) parts.push(`${khz(track.sampleRate)} kHz`);
  } else {
    if (track.bitDepth && track.bitDepth > 0) parts.push(`${track.bitDepth}-bit`);
    if (track.sampleRate) parts.push(`${khz(track.sampleRate)} kHz`);
  }
  return parts.join(" · ");
}

/** "16-bit" or "16–24-bit": the unit of the low value is left off. */
function range(values: number[], unit: (n: number) => string): string {
  const low = Math.min(...values);
  const high = Math.max(...values);
  return low === high ? unit(low) : `${unit(low).replace(/[^\d.]+$/, "")}–${unit(high)}`;
}

/**
 * The quality of an album for its chip. One quality for all songs: that quality. Songs of
 * different quality: the range when they share a format ("FLAC · 16–24-bit · 44.1–96 kHz"),
 * "Mixed quality" when the formats differ. The tooltip counts each quality.
 */
export function albumQualityChip(album: Pick<Album, "tracks">): { text: string; title?: string } {
  const counts = new Map<string, number>();
  for (const track of album.tracks) {
    const label = trackQuality(track);
    counts.set(label, (counts.get(label) ?? 0) + 1);
  }
  if (counts.size === 0) return { text: "" };
  if (counts.size === 1) return { text: [...counts.keys()][0] ?? "" };
  const title = [...counts]
    .sort((a, b) => b[1] - a[1])
    .map(([label, n]) => `${n} × ${label}`)
    .join("\n");
  const formats = new Set(album.tracks.map((t) => t.format));
  if (formats.size > 1) return { text: "Mixed quality", title };
  const [format] = [...formats];
  const lossyFormat = lossy.has(format ?? "");
  const rates = album.tracks.map((t) => t.sampleRate).filter((n): n is number => !!n);
  const bits = album.tracks.map((t) => t.bitDepth).filter((n): n is number => !!n);
  const kbps = album.tracks.map((t) => t.bitrate).filter((n): n is number => !!n);
  const parts = [format ?? "Audio"];
  if (lossyFormat) {
    if (kbps.length) parts.push(range(kbps, (n) => `${n} kbps`));
  } else {
    if (bits.length) parts.push(range(bits, (n) => `${n}-bit`));
    if (rates.length) parts.push(range(rates, (n) => `${khz(n)} kHz`));
  }
  return { text: parts.join(" · "), title };
}

export function trackTitle(track: TrackInfo): string {
  return track.title ?? track.fileName.replace(/\.[^.]+$/, "");
}

export function duration(ms: number): string {
  const s = Math.round(ms / 1000);
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
}

export function fileName(path: string): string {
  return path.split("/").pop() ?? path;
}

/** Shortens /home/<user>/… to ~/… for display. */
export function shortPath(path: string): string {
  return path.replace(/^\/home\/[^/]+/, "~");
}

/** The time left, rounded so the number does not jump about: "about 20 s left", "about 2 min left". */
export function etaText(secs: number | null | undefined): string {
  if (secs === null || secs === undefined) return "Estimating…";
  if (secs < 3) return "almost done";
  if (secs < 60) return `about ${Math.max(5, Math.round(secs / 5) * 5)} s left`;
  const minutes = Math.ceil(secs / 60);
  if (minutes < 60) return `about ${minutes} min left`;
  const hours = Math.floor(minutes / 60);
  const rest = minutes % 60;
  return `about ${hours} h${rest ? ` ${rest} min` : ""} left`;
}

/** The counter of a long job: "Saving 5 of 22 songs…", "Converting 3 of 10…". */
export function progressLabel(p: SyncProgress | null | undefined): string {
  if (!p) return "Starting…";
  const at = (n: number, of: number) => `${Math.min(Math.max(n, 1), Math.max(of, 1))} of ${of}`;
  switch (p.phase) {
    case "convert":
      return `Converting ${at(p.convertIndex ?? p.index + 1, p.convertCount ?? p.count)}…`;
    case "tags":
      return `Saving ${at(p.index + 1, p.count)} ${p.count === 1 ? "song" : "songs"}…`;
    case "copy":
      return `Copying ${at(p.index + 1, p.count)}…`;
    case "verify":
      return `Checking ${at(p.index + 1, p.count)}…`;
    case "cover":
      return "Writing cover…";
    default:
      return "Finishing…";
  }
}
