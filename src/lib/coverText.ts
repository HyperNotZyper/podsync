import type { CoverProfile, CoverStatus } from "./types";

/** Shown after every cover change: PodSync cannot make the iPod import it. */
export const AFTER_COVER_CHANGE =
  "Eject the iPod and let Folder Sync run (or start it from Settings > Folder Sync on the iPod), then reconnect and choose Check Folder Sync log.";

/** Above the Cover Check list. */
export const COVER_CHECK_NOTE =
  "OK means the file meets the known requirements and the iPod did not reject it in its last run. PodSync cannot see what the iPod screen shows, so check a few covers on the iPod itself.";

export const NO_LOG = "No Folder Sync log found (Folder Sync not installed or not run yet).";

export const PROFILE_TEXT: Record<CoverProfile, string> = {
  A: "profile A (standard Huffman tables)",
  B: "profile B (optimized Huffman tables)",
};

export const STATUS_TEXT: Record<CoverStatus, string> = {
  ok: "OK",
  waiting: "Fixed, waiting for the iPod to import it",
  notRejected: "Not rejected in the last Folder Sync run",
  needsFix: "Needs fix",
  rejected: "Rejected by iPod",
  markedWrong: "Marked as wrong",
  noCover: "No cover file",
  unreadable: "Unreadable",
};
