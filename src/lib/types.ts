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
  /** kbit/s, as far as the file says. */
  bitrate?: number | null;
  pictures: PictureInfo[];
  /** Track and disc number taken from the file name when the tags lack them. */
  nameTrack?: number | null;
  nameDisc?: number | null;
  /** Source songs: already on the iPod. */
  onIpod?: boolean;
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
  | "coverNotSafe"
  | "trackNumbers";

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
  /** What the tags and file names say about the order of the songs. */
  order?: AlbumOrder;
}

export type AlbumOrder =
  | { state: "fine" }
  | {
      state: "fromNames";
      numbers: {
        path: string;
        fileName: string;
        from: string;
        track: number;
        disc: number | null;
      }[];
    }
  | { state: "unclear"; reason: string };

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
  fix: CheckFix | null;
  /** Other fixes of the same check, such as "Remove from iPod" next to "Convert". */
  moreFixes?: CheckFix[];
}

export interface CheckFix {
  action: string;
  label: string;
  confirm: string | null;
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

export type UnplayableChoice = "convert" | "skip";

export interface SyncOptions {
  writeCovers: boolean;
  overwriteCovers: boolean;
  covers: Record<string, CoverSource>;
  tagEdits: Record<string, TagEdit>;
  /** Only these songs (source files) of an album, by album id; other albums are synced whole. */
  songs: Record<string, string[]>;
  /** What to do with songs the iPod cannot play; null until the user chose. */
  unplayable: UnplayableChoice | null;
  convertMode: "unplayable" | "saveBattery";
}

export interface PlannedCopy {
  source: string;
  dest: string;
  rel: string;
  size: number;
  edit: TagEdit | null;
  tagChanges: string[];
  /** Set when the iPod gets a converted FLAC copy; `size` is then an estimate. */
  convert?: {
    rate: number;
    bits: number;
    channels: number;
    downmix: boolean;
    description: string;
  } | null;
  /** "FLAC · 24-bit · 192 kHz" of the original. */
  quality?: string;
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
  /** Songs the iPod cannot play. */
  affected?: AffectedSong[];
  /** Such songs exist and nothing has been chosen yet. */
  needsDecision?: boolean;
  convertCount?: number;
  missingExtensions?: { id: string; name: string; songs: number }[];
}

export interface AffectedSong {
  albumId: string;
  album: string;
  artist: string;
  source: string;
  fileName: string;
  quality: string;
  reasons: string[];
  convertible: boolean;
  conversion: string | null;
}

export interface SyncProgress {
  phase: "copy" | "convert" | "verify" | "cover" | "tags" | "done";
  file: string;
  index: number;
  count: number;
  bytesDone: number;
  bytesTotal: number;
  /** While converting: which file (from 1) and how many. */
  convertIndex?: number;
  convertCount?: number;
  /** Seconds left from the speed measured so far; absent until there is enough to go on. */
  etaSecs?: number | null;
}

/** What a run of tag writes did (Edit tags, Merge, Fix track order). */
export interface TagOutcome {
  backup: TagBackup | null;
  done: number;
  total: number;
  cancelled: boolean;
  inPlace: number;
  rewritten: number;
}

export interface FixOption {
  /** The songs it changes; empty for a fix on the album folder. */
  files?: string[];
  id: string;
  label: string;
  /** Exactly what changes, one line each. */
  preview: string[];
  safe: boolean;
  edits: { path: string; edit: TagEdit }[];
}

export interface FixProblem {
  id: string;
  title: string;
  consequence: string;
  songs: string[];
  options: FixOption[];
  defaultOption: string | null;
  note: string | null;
}

export interface FixPlan {
  albumId: string;
  title: string;
  side: "ipod" | "source";
  problems: FixProblem[];
}

export interface FixReport {
  /** What the fixes were about: a song title for one song, otherwise the album. */
  subject?: string;
  problemsFixed: number;
  filesChanged: number;
  converted: number;
  removed: number;
  covers: number;
  backup: TagBackup | null;
  cancelled: boolean;
  done: string[];
  notDone: string[];
  errors: string[];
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
  converted?: number;
  tagEdits: number;
  tagBackup: string | null;
  cancelled: boolean;
}

export interface TagBackup {
  id: string;
  created: string;
  description: string;
  entries: { path: string; changes: string[] }[];
  /** Cover files a Fix replaced; their old versions are kept for Undo. */
  files?: { path: string; saved: string | null }[];
  undone: boolean;
}

export interface Settings {
  sourceDirs: string[];
  sourcesChosen: boolean;
  lastIpod: string | null;
  lastIpodId: string | null;
  /** Mount an iPod that is plugged in but not mounted (Linux). */
  autoMount?: boolean;
  autoSync: boolean;
  autoEject: boolean;
  overwriteCovers: boolean;
  writeCovers: boolean;
  /** Set by "Remember my choice"; null asks every time. */
  convertChoice?: UnplayableChoice | null;
  saveBattery?: boolean;
}

export interface AboutInfo {
  version: string;
  license: string;
  logFile: string;
}

export interface ExtensionRow {
  id: string;
  name: string;
  file: string;
  neededFor: string;
  installed: boolean;
  /** Missing only because PODSYNC_SIMULATE_MISSING_EXTENSIONS says so. */
  simulated: boolean;
  /** Songs on the selected iPod that need it. */
  onIpod: number;
  /** Songs in the music folder on this computer that need it. */
  inMusic: number;
}

export interface ExtensionStatus {
  rows: ExtensionRow[];
  /** Whether the music folder was scanned; without it inMusic says nothing. */
  musicScanned: boolean;
  simulation: { missing: string[]; unknown: string[]; validIds: string[] };
}

export interface LowerItem {
  ipod: string;
  original: string;
  rel: string;
  fileName: string;
  line: string;
  sizeNow: number;
  sizeAfter: number;
}

export interface LowerPlan {
  /** A song title, the album, or "N albums". */
  subject: string;
  items: LowerItem[];
  /** Songs whose original is not in the music folder; left alone. */
  noOriginal: string[];
  /** Songs that already are 16-bit and 48 kHz or less. */
  alreadyLight: string[];
  sizeNow: number;
  sizeAfter: number;
  summary: string;
}

export interface LowerReport {
  subject: string;
  done: number;
  total: number;
  cancelled: boolean;
  errors: string[];
  bytesBefore: number;
  bytesAfter: number;
}

export interface FoundIpod {
  drive: string;
  model: string;
  /** The data partition, such as /dev/sdb2; null when it is not clear which. */
  device: string | null;
  mountedAt: string | null;
}

export interface UdisksStatus {
  /** Linux: PodSync mounts and ejects through udisks2. */
  supported: boolean;
  /** udisks2 answers on the system bus. */
  available: boolean;
  ipods: FoundIpod[];
  hint: string | null;
}

export type CoverProfile = "A" | "B";

export type CoverStatus =
  | "ok"
  | "waiting"
  | "notRejected"
  | "needsFix"
  | "rejected"
  | "markedWrong"
  | "noCover"
  | "unreadable";

export interface RejectedCover {
  path: string;
  message: string;
  folder: string | null;
}

/** What Reprise/FolderSync.log says about the last Folder Sync run. */
export interface FolderSyncLog {
  found: boolean;
  result: number | null;
  ok: boolean | null;
  toParse: number | null;
  summary: Record<string, string>;
  rejected: RejectedCover[];
  unknown: string[];
  raw: string[];
}

export interface CoverFileFacts {
  format: string;
  width: number;
  height: number;
  coding: string;
  sampling: string;
  bytes: number;
}

export interface CoverRow {
  albumId: string;
  album: string;
  folder: string;
  rel: string | null;
  file: string | null;
  status: CoverStatus;
  reasons: string[];
  facts: CoverFileFacts | null;
  rejected: string | null;
  embeddedArt: boolean;
  profileWritten: CoverProfile | null;
}

export interface CoverScan {
  rows: CoverRow[];
  cancelled: boolean;
  summary: string;
}

/** One album for Fix covers; no profile means A, or B when A was already written and failed. */
export interface CoverAsk {
  albumId: string;
  rewrite?: boolean;
  force?: boolean;
  profile?: CoverProfile;
}

export interface CoverItem {
  albumId: string;
  album: string;
  folder: string;
  rel: string;
  replaces: string | null;
  reasons: string[];
  source: string;
  change: string;
  profile: CoverProfile;
  rewrite: boolean;
}

export interface CoverPlan {
  items: CoverItem[];
  skipped: string[];
}

export interface CoverReport {
  done: number;
  total: number;
  cancelled: boolean;
  errors: string[];
  backup: TagBackup | null;
  written: [string, CoverProfile][];
}

export type Playable = "makePlayable" | "saveBattery";

export interface BatchItem {
  problem: string;
  option: string;
  label: string;
  preview: string[];
  undo: boolean;
}

export interface BatchAlbum {
  albumId: string;
  title: string;
  items: BatchItem[];
}

export interface NeedProblem {
  /** Stable, so equal problems can be grouped ("other-NoAlbum"). */
  id: string;
  title: string;
  note: string | null;
}

export interface NeedsInput {
  albumId: string;
  title: string;
  /** The folder under /Music, which tells albums with the same (or no) name apart. */
  folder: string | null;
  problems: NeedProblem[];
}

/** What Fix all would do, for every album with a warning. */
export interface BatchPlan {
  albums: BatchAlbum[];
  needsInput: NeedsInput[];
  asksPlayable: boolean;
  withUndo: number;
  withoutUndo: number;
  summary: string;
}

export interface AlbumResult {
  albumId: string;
  title: string;
  ok: boolean;
  summary: string;
  errors: string[];
  backup: string | null;
}

export interface BatchReport {
  subject: string;
  results: AlbumResult[];
  cancelled: boolean;
  notStarted: number;
  backups: string[];
}
