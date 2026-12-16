import type { Album, TrackInfo } from "./types";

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

/** "24-bit · 96 kHz", or null for plain CD quality and lossy files. */
export function qualityLabel(bits: number | null, rate: number | null): string | null {
  if (!bits || !rate) return null;
  if (bits <= 16 && rate <= 48_000) return null;
  const khz = rate / 1000;
  return `${bits}-bit · ${Number.isInteger(khz) ? khz : khz.toFixed(1)} kHz`;
}

export function albumQuality(album: Album): string | null {
  return qualityLabel(album.maxBitDepth, album.maxSampleRate);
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
