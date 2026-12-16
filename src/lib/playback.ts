import type { DeviceInfo, TrackInfo } from "./types";

const normalize = (name: string) => name.toLowerCase().replace(/[-_ ]/g, "");

/**
 * Whether a song needs a RepriseOS extension that the iPod does not have, so it would show in the
 * library but stay at 0:00. Only known when the iPod has a /Reprise folder to look in.
 */
export function wontPlay(track: TrackInfo, device: DeviceInfo | null): boolean {
  if (!device?.reprise || !track.needs) return false;
  return !(device.extensions ?? []).includes(normalize(track.needs));
}
