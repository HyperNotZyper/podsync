// A backend without Rust: for vitest and for `pnpm dev` in a plain browser.
import { type Backend, type EventChannel, setBackend } from "../lib/backend";
import type {
  Library,
  Settings,
  SyncPlan,
  SyncProgress,
  SyncReport,
  TagOutcome,
} from "../lib/types";
import { demoChecks, demoDevice, ipodLibrary, sourceLibrary } from "./fixtures";

export interface MockOptions {
  device?: boolean;
  settings?: Partial<Settings>;
  handlers?: Record<string, (args: Record<string, unknown>) => unknown>;
}

export interface Mock extends Backend {
  calls: { command: string; args: Record<string, unknown> }[];
  emit: (event: string, payload: unknown) => void;
}

const coverDataUrl =
  "data:image/svg+xml;utf8," +
  encodeURIComponent(
    '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><defs><linearGradient id="g" x2="1" y2="1"><stop stop-color="#ffb35c"/><stop offset="1" stop-color="#7a2cc4"/></linearGradient></defs><rect width="10" height="10" fill="url(#g)"/></svg>',
  );

/** The mock's app version; the real one comes from the app's own metadata. */
export const DEMO_VERSION = "1.0.0";

export function createMockBackend(options: MockOptions = {}): Mock {
  const listeners = new Map<string, Set<(payload: unknown) => void>>();
  const calls: Mock["calls"] = [];
  const withDevice = options.device ?? true;
  let settings: Settings = {
    sourceDirs: ["/home/demo/Music/Tidal"],
    sourcesChosen: true,
    lastIpod: null,
    lastIpodId: null,
    autoSync: false,
    autoEject: false,
    overwriteCovers: false,
    writeCovers: true,
    ...options.settings,
  };
  let source: Library | null = null;

  const plan = (albumIds: string[]): SyncPlan => {
    const albums = sourceLibrary().albums.filter((a) => albumIds.includes(a.id));
    const planned = albums.map((a) => ({
      albumId: a.id,
      title: a.title,
      artist: a.artist,
      folder: a.title,
      newFolder: true,
      copies: a.tracks.map((t) => ({
        source: t.path,
        dest: `${demoDevice.root}/Music/${a.title}/${t.fileName}`,
        rel: `/Music/${a.title}/${t.fileName}`,
        size: t.size,
        edit: null,
        tagChanges: [],
      })),
      cover: {
        dest: `${demoDevice.root}/Music/${a.title}/cover.jpg`,
        rel: `/Music/${a.title}/cover.jpg`,
        source: { kind: "track" as const, path: a.tracks[0]?.path ?? "" },
        description: "320x320 baseline JPEG from embedded art",
        replaces: false,
      },
      skipped: [],
      notes: [],
    }));
    const bytes = albums.reduce((n, a) => n + a.size, 0);
    return {
      ipodRoot: demoDevice.root,
      albums: planned,
      copyCount: planned.reduce((n, a) => n + a.copies.length, 0),
      bytes,
      free: demoDevice.free,
      enoughSpace: true,
      coverCount: planned.length,
      tagChangeCount: 0,
      skipCount: 0,
      warnings: [],
    };
  };
  let lastPlan: SyncPlan | null = null;

  const handlers: Record<string, (args: Record<string, unknown>) => unknown> = {
    get_settings: () => settings,
    save_settings: (a) => {
      settings = a.settings as Settings;
    },
    log_line: (a) => mock.emit("log", { line: `[demo] ${String(a.message)}` }),
    open_log_folder: () => undefined,
    about: () => ({
      version: DEMO_VERSION,
      license: "GNU GENERAL PUBLIC LICENSE\nVersion 3",
      logFile: "~/.local/share/podsync/logs/podsync-demo.log",
    }),
    cover_image: () => coverDataUrl,
    list_devices: () => (withDevice ? [demoDevice] : []),
    device_info: () => demoDevice,
    device_checks: () => demoChecks,
    udisks_status: () => ({ supported: true, available: true, ipods: [], hint: null }),
    mount_ipod_now: () => "/run/media/demo/IPOD",
    extension_status: () => ({
      rows: [
        [
          "folder-sync",
          "Folder Sync",
          "needed to import everything in /Music into the iPod's library",
        ],
        [
          "codec",
          "Codec (shared library)",
          "needed by FLAC, Opus, Vorbis, WavPack and Hi-Res WAV/AIFF",
        ],
        ["flac", "FLAC", "needed for .flac files"],
        ["opus", "Opus", "needed for Opus files (.opus, .ogg, .oga)"],
        ["vorbis", "Vorbis", "needed for Vorbis files (.ogg, .oga)"],
        ["wavpack", "WavPack", "needed for .wv files"],
        ["hires-wav", "Hi-Res WAV/AIFF", "needed for hi-res .wav, .aif, .aiff files"],
      ].map(([id, name, neededFor]) => ({
        id,
        name,
        file: `${id}.rvx`,
        neededFor,
        installed: true,
        simulated: false,
        onIpod: 0,
        inMusic: 0,
      })),
      musicScanned: false,
      simulation: { missing: [], unknown: [], validIds: [] },
    }),
    run_fix: () => "Renamed ArtworkDB to ArtworkDB.bak.",
    eject: () => undefined,
    remember_ipod: () => undefined,
    find_music_folders: () => [
      {
        path: "/home/demo/Music",
        label: "Music folder",
        files: 412,
        bytes: 9_800_000_000,
        truncated: false,
      },
      {
        path: "/home/demo/Music/Tidal",
        label: "Tidal downloads",
        files: 120,
        bytes: 4_100_000_000,
        truncated: false,
      },
      {
        path: "/home/demo/Downloads",
        label: "Downloads",
        files: 8,
        bytes: 120_000_000,
        truncated: false,
      },
    ],
    scan_source: (a) => {
      if (Array.isArray(a.roots))
        settings = { ...settings, sourceDirs: a.roots as string[], sourcesChosen: true };
      const channel = a.onProgress as EventChannel<unknown>;
      channel.onmessage({ done: 7, total: 7, file: "" });
      source = sourceLibrary();
      return source;
    },
    scan_ipod: () => ipodLibrary(),
    source_library: () => source,
    remove_ipod_album: () => 2,
    set_ipod_cover: () => true,
    plan_sync: (a) => {
      lastPlan = plan(a.albumIds as string[]);
      return lastPlan;
    },
    run_sync: (a) => {
      const channel = a.onProgress as EventChannel<SyncProgress>;
      const p = lastPlan ?? plan([]);
      channel.onmessage({
        phase: "copy",
        file: p.albums[0]?.copies[0]?.rel ?? "",
        index: 0,
        count: p.copyCount,
        bytesDone: 0,
        bytesTotal: p.bytes,
      });
      const report: SyncReport = {
        copied: p.copyCount,
        verified: p.copyCount,
        bytes: p.bytes,
        skipped: [],
        failed: [],
        mismatched: [],
        covers: p.coverCount,
        tagEdits: 0,
        tagBackup: null,
        cancelled: false,
      };
      return report;
    },
    cancel_sync: () => undefined,
    plan_fix_all: () => ({
      albums: [],
      needsInput: [],
      asksPlayable: false,
      withUndo: 0,
      withoutUndo: 0,
      summary: "Nothing can be fixed without your input.",
    }),
    undo_many: () => ({ undone: 0, errors: [] }),
    folder_sync_log: () => ({
      found: false,
      result: null,
      ok: null,
      toParse: null,
      summary: {},
      rejected: [],
      unknown: [],
      raw: [],
    }),
    scan_covers: () => ({ rows: [], cancelled: false, summary: "0 covers" }),
    cancel_cover_scan: () => undefined,
    mark_cover: () => undefined,
    cover_report: () => "PodSync Cover Check report",
    edit_tags: (a): TagOutcome => ({
      backup: {
        id: "backup-1",
        created: "2026-12-16T12:00:00Z",
        description: String(a.description),
        entries: (a.paths as string[]).map((path) => ({ path, changes: [] })),
        undone: false,
      },
      done: (a.paths as string[]).length,
      total: (a.paths as string[]).length,
      cancelled: false,
      inPlace: (a.paths as string[]).length,
      rewritten: 0,
    }),
    list_tag_backups: () => [],
    undo_tags: (a) => ({
      id: a.id,
      created: "",
      description: "Edit tags",
      entries: [],
      undone: true,
    }),
    match_tracks_on: (a) => (a.paths as string[]).map(() => null),
    ...options.handlers,
  };

  const mock: Mock = {
    calls,
    emit(event, payload) {
      for (const listener of listeners.get(event) ?? []) listener(payload);
    },
    async invoke<T>(command: string, args: Record<string, unknown> = {}) {
      calls.push({ command, args });
      const handler = handlers[command];
      if (!handler) throw new Error(`No mock for ${command}`);
      return (await handler(args)) as T;
    },
    createChannel<T>() {
      return { onmessage: (_: T) => undefined } as EventChannel<T>;
    },
    async listen<T>(event: string, handler: (payload: T) => void) {
      const set = listeners.get(event) ?? new Set();
      set.add(handler as (payload: unknown) => void);
      listeners.set(event, set);
      return () => set.delete(handler as (payload: unknown) => void);
    },
    pickFolder: async () => "/home/demo/Music/Tidal",
    pickImage: async () => "/home/demo/cover.jpg",
    openUrl: async () => undefined,
  };
  return mock;
}

export function installDemoBackend() {
  setBackend(createMockBackend());
}
