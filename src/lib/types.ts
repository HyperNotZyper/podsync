// Mirrors of the Rust types in podsync-core (serde camelCase).

export interface PictureInfo {
  front: boolean;
  mime: string;
  bytes: number;
  hash: string;
}

export interface TrackInfo {
  path: string;
  fileName: string;
  size: number;
  modified: number;
  format: string;
  title: string | null;
  artist: string | null;
  album: string | null;
  albumArtist: string | null;
  compilation: boolean;
  track: number | null;
  disc: number | null;
  year: string | null;
  genre: string | null;
  durationMs: number;
  sampleRate: number | null;
  bitDepth: number | null;
  channels: number | null;
  pictures: PictureInfo[];
  /** The RepriseOS extension that plays the file ("flac", "opus", "hires-wav", …); null for Apple's player. */
  needs?: string | null;
  codecProblems?: TrackProblem[];
}

export type TrackProblem =
  | { kind: "tooManyChannels" }
  | { kind: "sampleRateTooHigh"; max: number }
  | { kind: "sampleRateTooLow" }
  | { kind: "unplayable"; reason: string }
  | { kind: "converted" }
  | { kind: "tooLarge" }
  | { kind: "noAlbum" };

export type IssueKind =
  | "tooManyChannels"
  | "sampleRateTooHigh"
  | "sampleRateTooLow"
  | "unplayable"
  | "converted"
  | "tooLarge"
  | "noAlbum"
  | "split"
  | "mixedCovers"
  | "noCover"
  | "coverNotSafe";

export interface Issue {
  kind: IssueKind;
  severity: "warning" | "notice";
  message: string;
  tracks: string[];
}

export type AlbumStatus = "new" | "partial" | "onIpod";

export interface Album {
  id: string;
  title: string;
  albumTag: string | null;
  artist: string;
  compilation: boolean;
  tracks: TrackInfo[];
  dirs: string[];
  folder: string | null;
  coverFile: string | null;
  size: number;
  formats: string[];
  maxSampleRate: number | null;
  maxBitDepth: number | null;
  issues: Issue[];
  status: AlbumStatus;
  onIpod: number;
  ipodFolder: string | null;
}

export interface Library {
  root: string;
  /** Music library: every folder scanned. */
  roots?: string[];
  /** Music library: chosen folders that are not there right now. */
  missing?: string[];
  albums: Album[];
  loose: TrackInfo[];
  trackCount: number;
  bytes: number;
  errors: { path: string; message: string }[];
  cached: number;
}

export interface ScanProgress {
  done: number;
  total: number;
  file: string;
}

export interface DeviceInfo {
  root: string;
  name: string;
  device: string | null;
  filesystem: string;
  readOnly: boolean;
  capacity: number;
  free: number;
  model: string | null;
  modelName?: string | null;
  serial?: string | null;
  /** Stable across mount points: FireWire GUID or volume id. */
  id?: string;
  audioCodecs?: string[];
  /** Installed RepriseOS extensions, lower case without dashes. */
  extensions?: string[];
  reprise?: boolean;
  warning: string | null;
}

/** A folder offered for the music library, found without searching the whole disk. */
export interface MusicFolder {
  path: string;
  label: string;
  files: number;
  bytes: number;
  truncated: boolean;
}

export type CheckStatus = "ok" | "warning" | "info";

export interface Check {
  id: string;
  title: string;
  status: CheckStatus;
  summary: string;
  detail: string;
  items: string[];
  fix: { action: string; label: string; confirm: string | null } | null;
}

export type CoverSource = { kind: "file"; path: string } | { kind: "track"; path: string };

export interface TagEdit {
  title?: string;
  artist?: string;
  album?: string;
  albumArtist?: string;
  genre?: string;
  year?: string;
  track?: string;
  disc?: string;
  compilation?: boolean;
}

export interface SyncOptions {
  writeCovers: boolean;
  overwriteCovers: boolean;
  covers: Record<string, CoverSource>;
  tagEdits: Record<string, TagEdit>;
}

export interface PlannedCopy {
  source: string;
  dest: string;
  rel: string;
  size: number;
  edit: TagEdit | null;
  tagChanges: string[];
}

export interface PlannedCover {
  dest: string;
  rel: string;
  source: CoverSource;
  description: string;
  replaces: boolean;
}

export interface Skipped {
  source: string;
  rel: string | null;
  reason: string;
}

export interface PlannedAlbum {
  albumId: string;
  title: string;
  artist: string;
  folder: string;
  newFolder: boolean;
  copies: PlannedCopy[];
  cover: PlannedCover | null;
  skipped: Skipped[];
  notes: string[];
}

export interface SyncPlan {
  ipodRoot: string;
  albums: PlannedAlbum[];
  copyCount: number;
  bytes: number;
  free: number;
  enoughSpace: boolean;
  coverCount: number;
  tagChangeCount: number;
  skipCount: number;
  warnings: string[];
}

export interface SyncProgress {
  phase: "copy" | "verify" | "cover" | "tags" | "done";
  file: string;
  index: number;
  count: number;
  bytesDone: number;
  bytesTotal: number;
}

export interface Failure {
  rel: string;
  error: string;
}

export interface SyncReport {
  copied: number;
  verified: number;
  bytes: number;
  skipped: Skipped[];
  failed: Failure[];
  mismatched: Failure[];
  covers: number;
  tagEdits: number;
  tagBackup: string | null;
  cancelled: boolean;
}

export interface TagBackup {
  id: string;
  created: string;
  description: string;
  entries: { path: string; changes: string[] }[];
  undone: boolean;
}

export interface Settings {
  sourceDirs: string[];
  sourcesChosen: boolean;
  lastIpod: string | null;
  lastIpodId: string | null;
  autoSync: boolean;
  autoEject: boolean;
  overwriteCovers: boolean;
  writeCovers: boolean;
}

export interface AboutInfo {
  version: string;
  license: string;
  logFile: string;
}
