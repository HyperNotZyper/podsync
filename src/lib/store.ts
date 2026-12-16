import React from "react";
import { backend, backendAvailable, type EventChannel, errorText } from "./backend";
import { hasWarning } from "./filters";
import { appendSessionLog } from "./sessionLog";
import type {
  CoverSource,
  DeviceInfo,
  Library,
  MusicFolder,
  ScanProgress,
  Settings,
  SyncOptions,
  SyncProgress,
  TagBackup,
  TagEdit,
  UnplayableChoice,
} from "./types";

export interface ScanState {
  status: "idle" | "scanning" | "ready" | "error";
  progress: ScanProgress | null;
  error: string | null;
}

/** "3 new albums are ready", shown when an iPod appears. */
export interface InsertNotice {
  deviceName: string;
  /** New albums that can be synced as they are. */
  albumIds: string[];
  /** New albums with a warning; they are left for you to look at. */
  withWarnings: number;
}

export interface FolderChoice {
  open: boolean;
  status: "searching" | "ready";
  candidates: MusicFolder[];
}

export interface AppState {
  settings: Settings;
  devices: DeviceInfo[];
  device: DeviceInfo | null;
  deviceStatus: "looking" | "ready" | "absent";
  deviceError: string | null;
  ejected: boolean;
  source: Library | null;
  ipod: Library | null;
  sourceScan: ScanState;
  ipodScan: ScanState;
  selected: string[];
  options: SyncOptions;
  lastBackup: TagBackup | null;
  folderChoice: FolderChoice;
  insertNotice: InsertNotice | null;
  /** Several iPods and none was used last: the user picks. */
  choosingDevice: boolean;
  mountError: string | null;
  /** A sync the app opens by itself: from the notice's Sync button, or automatic if chosen. */
  syncRequest: { albumIds: string[]; auto: boolean } | null;
  /** A write to the iPod or the music folder that is running: its progress and Cancel. */
  task: Task | null;
}

export interface Task {
  title: string;
  progress: SyncProgress | null;
  cancelling: boolean;
}

const idleScan: ScanState = { status: "idle", progress: null, error: null };

export const initialState: AppState = {
  settings: {
    sourceDirs: [],
    sourcesChosen: false,
    lastIpod: null,
    lastIpodId: null,
    autoMount: true,
    autoSync: false,
    autoEject: false,
    overwriteCovers: false,
    writeCovers: true,
    convertChoice: null,
    saveBattery: false,
  },
  devices: [],
  device: null,
  deviceStatus: "looking",
  deviceError: null,
  ejected: false,
  source: null,
  ipod: null,
  sourceScan: idleScan,
  ipodScan: idleScan,
  selected: [],
  options: {
    writeCovers: true,
    overwriteCovers: false,
    covers: {},
    tagEdits: {},
    songs: {},
    unplayable: null,
    convertMode: "unplayable",
  },
  lastBackup: null,
  folderChoice: { open: false, status: "ready", candidates: [] },
  insertNotice: null,
  choosingDevice: false,
  mountError: null,
  syncRequest: null,
  task: null,
};

let state: AppState = initialState;
const listeners = new Set<() => void>();
let stopWatches: (() => void)[] = [];
/** The music scan in progress, so a plugged-in iPod waits for it before counting new albums. */
let sourceDone: Promise<void> = Promise.resolve();

export const getState = () => state;

/** Bumped when the store is reset, so runs that were waiting for a moment are dropped. */
let epoch = 0;

const pause = (ms: number) => new Promise<void>((resolve) => setTimeout(resolve, ms));

/**
 * Runs a job so that asking for it several times at once does it once. Calls made before it
 * starts (it waits a moment) share that run; a call made while it runs gets one more run after
 * it, because things may have changed since it began. A write to the iPod used to start three
 * scans in the same second; now it starts one.
 */
function coalesced(job: () => Promise<void>, delay = 40): () => Promise<void> {
  let running: Promise<void> | null = null;
  let waiting: { epoch: number; promise: Promise<void> } | null = null;
  return () => {
    if (waiting && waiting.epoch === epoch) return waiting.promise;
    const mine = epoch;
    const start = () => {
      if (waiting?.epoch === mine) waiting = null;
      if (mine !== epoch) return Promise.resolve();
      running = job().finally(() => {
        running = null;
      });
      return running;
    };
    const promise = running ? running.then(start, start) : pause(delay).then(start);
    waiting = { epoch: mine, promise };
    return promise;
  };
}

function set(patch: Partial<AppState> | ((s: AppState) => Partial<AppState>)) {
  state = { ...state, ...(typeof patch === "function" ? patch(state) : patch) };
  for (const listener of listeners) listener();
}

export function subscribe(listener: () => void) {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

export function useApp(): AppState {
  return React.useSyncExternalStore(subscribe, getState);
}

export function resetStore(next: Partial<AppState> = {}) {
  epoch += 1;
  for (const stop of stopWatches) stop();
  stopWatches = [];
  sourceDone = Promise.resolve();
  state = { ...initialState, ...next };
  for (const listener of listeners) listener();
}

/** Loads settings, finds the music and the iPod, and starts following both. */
export async function startApp() {
  if (!backendAvailable()) {
    set({ deviceStatus: "absent", deviceError: "Open PodSync as a desktop app." });
    return;
  }
  const b = backend();
  try {
    const settings = await b.invoke<Settings>("get_settings");
    set({
      settings,
      options: {
        ...state.options,
        writeCovers: settings.writeCovers,
        overwriteCovers: settings.overwriteCovers,
        unplayable: settings.convertChoice ?? null,
        convertMode: settings.saveBattery ? "saveBattery" : "unplayable",
      },
    });
    if (settings.sourceDirs.length) void scanSources(settings.sourceDirs);
    else if (!settings.sourcesChosen) void openFolderChoice();
  } catch (error) {
    appendSessionLog(`Could not load settings: ${errorText(error)}`);
  }
  for (const stop of stopWatches) stop();
  stopWatches = [
    await b.listen<DeviceInfo[]>("devices-changed", (devices) => applyDevices(devices, true)),
    await b.listen("sources-changed", () => void refreshSourcesQuietly()),
    await b.listen<{ device: string; message: string }>("mount-failed", (problem) =>
      set({ mountError: problem.message }),
    ),
  ];
  try {
    const devices = await b.invoke<DeviceInfo[]>("list_devices");
    if (!(await reopenChosenFolder(devices))) applyDevices(devices, false);
  } catch (error) {
    set({ deviceStatus: "absent", deviceError: errorText(error) });
  }
}

/** An iPod folder chosen by hand last time is not a mount; open it again if it is still there. */
async function reopenChosenFolder(devices: DeviceInfo[]) {
  const root = state.settings.lastIpod;
  if (!root || devices.some((d) => d.root === root)) return false;
  try {
    const device = await backend().invoke<DeviceInfo>("device_info", { root });
    if (device.device) return false;
    set({ devices });
    await selectDevice(device);
    return true;
  } catch {
    return false;
  }
}

/** Follows iPods being plugged in and removed. `plugged` is false for what was already there. */
export function applyDevices(devices: DeviceInfo[], plugged = true) {
  const current = state.device;
  const before = new Set(state.devices.map((d) => d.id ?? d.root));
  set({ devices });
  if (current && !devices.some((d) => d.root === current.root)) {
    // A folder chosen by hand is not a mount point; keep it while it exists.
    if (current.device) {
      set({
        device: null,
        ipod: null,
        deviceStatus: "absent",
        ipodScan: idleScan,
        insertNotice: null,
      });
      void refreshSourceMarks();
    }
    return;
  }
  if (current) return;
  const { lastIpodId, lastIpod } = state.settings;
  const remembered =
    devices.find((d) => d.id !== undefined && d.id === lastIpodId) ??
    devices.find((d) => d.root === lastIpod);
  const preferred = remembered ?? (devices.length === 1 ? devices[0] : null);
  if (preferred) {
    const arrived = plugged && !before.has(preferred.id ?? preferred.root);
    void selectDevice(preferred, arrived);
  } else if (devices.length > 1) {
    set({ choosingDevice: true, deviceStatus: "absent" });
  } else {
    set({ deviceStatus: "absent", choosingDevice: false });
  }
}

/** Makes an iPod the current one and scans it. `arrived` is true when it was just plugged in. */
export async function selectDevice(device: DeviceInfo, arrived = false) {
  set({
    device,
    deviceStatus: "ready",
    deviceError: null,
    ejected: false,
    choosingDevice: false,
    mountError: null,
    insertNotice: null,
  });
  void backend()
    .invoke("remember_ipod", { root: device.root, id: device.id ?? null })
    .catch(() => undefined);
  set((s) => ({
    settings: { ...s.settings, lastIpod: device.root, lastIpodId: device.id ?? null },
  }));
  await scanIpod();
  await announceDevice(device, arrived);
}

/**
 * Says how many new albums are ready for this iPod. Nothing is written: the notice's Sync button
 * opens the preview, and only the optional automatic sync (off by default) runs by itself, and
 * only for an iPod that was just plugged in.
 */
async function announceDevice(device: DeviceInfo, arrived: boolean) {
  await sourceDone;
  if (state.device?.root !== device.root || !state.source || state.ipodScan.status !== "ready") {
    return;
  }
  if (device.readOnly) return;
  const fresh = state.source.albums.filter((a) => a.status === "new");
  const ready = fresh.filter((a) => !hasWarning(a));
  if (ready.length === 0) {
    if (fresh.length > 0) {
      set({ insertNotice: { deviceName: device.name, albumIds: [], withWarnings: fresh.length } });
    }
    return;
  }
  if (arrived && state.settings.autoSync) {
    set({ syncRequest: { albumIds: ready.map((a) => a.id), auto: true } });
    return;
  }
  set({
    insertNotice: {
      deviceName: device.name,
      albumIds: ready.map((a) => a.id),
      withWarnings: fresh.length - ready.length,
    },
  });
}

export function dismissNotice() {
  set({ insertNotice: null, mountError: null });
}

/** The notice's Sync button: select the new albums and open the sync preview. */
export function syncFromNotice() {
  const notice = state.insertNotice;
  if (!notice || notice.albumIds.length === 0) return;
  set({
    selected: notice.albumIds,
    insertNotice: null,
    syncRequest: { albumIds: notice.albumIds, auto: false },
  });
}

export function closeSyncRequest() {
  set({ syncRequest: null });
}

export function closeDeviceChoice() {
  set({ choosingDevice: false });
}

/** Lets the user pick an iPod folder by hand. */
export async function chooseIpodFolder() {
  const root = await backend().pickFolder("Choose the iPod (the folder with iPod_Control)");
  if (!root) return;
  try {
    const device = await backend().invoke<DeviceInfo>("device_info", { root });
    await selectDevice(device);
  } catch (error) {
    set({ deviceError: errorText(error) });
  }
}

export async function refreshDevice() {
  const root = state.device?.root;
  if (!root) return;
  try {
    const device = await backend().invoke<DeviceInfo>("device_info", { root });
    set({ device });
  } catch (error) {
    set({ deviceError: errorText(error) });
  }
}

/** Opens the music folder choice with what was found in the usual places. */
export async function openFolderChoice() {
  set({ folderChoice: { open: true, status: "searching", candidates: [] } });
  try {
    const candidates = await backend().invoke<MusicFolder[]>("find_music_folders");
    set((s) => ({ folderChoice: { ...s.folderChoice, status: "ready", candidates } }));
  } catch (error) {
    appendSessionLog(`Could not look for music folders: ${errorText(error)}`);
    set((s) => ({ folderChoice: { ...s.folderChoice, status: "ready" } }));
  }
}

export function closeFolderChoice() {
  set((s) => ({ folderChoice: { ...s.folderChoice, open: false } }));
}

/** The folders the next music scan reads: the latest ones asked for. */
let wantedRoots: string[] = [];

const sourceFlight = coalesced(async () => {
  const roots = wantedRoots;
  const channel = backend().createChannel<ScanProgress>();
  channel.onmessage = (progress) => set((s) => ({ sourceScan: { ...s.sourceScan, progress } }));
  set({ sourceScan: { status: "scanning", progress: null, error: null } });
  try {
    const source = await backend().invoke<Library>("scan_source", { roots, onProgress: channel });
    const ids = new Set(source.albums.map((a) => a.id));
    set((s) => ({
      source,
      sourceScan: { status: "ready", progress: null, error: null },
      selected: s.selected.filter((id) => ids.has(id)),
    }));
  } catch (error) {
    set({ sourceScan: { status: "error", progress: null, error: errorText(error) } });
  }
});

/** Scans these folders together and remembers them. Asking twice at once scans once. */
export function scanSources(roots: string[]): Promise<void> {
  wantedRoots = roots;
  set((s) => ({
    sourceScan: { status: "scanning", progress: null, error: null },
    settings: { ...s.settings, sourceDirs: roots, sourcesChosen: true },
  }));
  sourceDone = sourceFlight();
  // An iPod that was already there is told about the albums this scan found.
  void sourceDone.then(announceCurrent);
  return sourceDone;
}

/** Counts the new albums again for the iPod in use, after the music changed. */
function announceCurrent() {
  const device = state.device;
  if (device) void announceDevice(device, false);
}

/**
 * Rescans after the watcher saw a change. The library on screen stays as it is until the new one
 * is ready, so nothing flickers; new albums then simply appear as "New".
 */
const quietFlight = coalesced(async () => {
  const roots = state.settings.sourceDirs;
  if (!roots.length || state.sourceScan.status === "scanning") return;
  const channel = backend().createChannel<ScanProgress>();
  try {
    const source = await backend().invoke<Library>("scan_source", { roots, onProgress: channel });
    const ids = new Set(source.albums.map((a) => a.id));
    set((s) => ({ source, selected: s.selected.filter((id) => ids.has(id)) }));
    announceCurrent();
  } catch (error) {
    appendSessionLog(`Could not update the music library: ${errorText(error)}`);
  }
});

function refreshSourcesQuietly() {
  return quietFlight();
}

const ipodFlight = coalesced(async () => {
  const root = state.device?.root;
  if (!root) return;
  const channel = backend().createChannel<ScanProgress>();
  channel.onmessage = (progress) => set((s) => ({ ipodScan: { ...s.ipodScan, progress } }));
  set({ ipodScan: { status: "scanning", progress: null, error: null } });
  try {
    const ipod = await backend().invoke<Library>("scan_ipod", { root, onProgress: channel });
    set({ ipod, ipodScan: { status: "ready", progress: null, error: null } });
    await Promise.all([refreshSourceMarks(), refreshDevice()]);
  } catch (error) {
    set({ ipodScan: { status: "error", progress: null, error: errorText(error) } });
  }
});

/** Reads the iPod again. Asking several times at once reads it once. */
export function scanIpod(): Promise<void> {
  if (!state.device) return Promise.resolve();
  return ipodFlight();
}

/** The library with "On iPod" marks updated after the iPod changed. */
async function refreshSourceMarks() {
  if (!state.source) return;
  try {
    const source = await backend().invoke<Library | null>("source_library");
    if (source) set({ source });
  } catch {
    // Keep the marks we have.
  }
}

export async function refreshAll() {
  const jobs: Promise<void>[] = [];
  if (state.settings.sourceDirs.length) jobs.push(scanSources(state.settings.sourceDirs));
  if (state.device) jobs.push(scanIpod());
  await Promise.all(jobs);
}

export function toggleSelected(id: string) {
  set((s) => {
    const on = s.selected.includes(id);
    const songs = { ...s.options.songs };
    // Taking an album off the list also forgets which of its songs were chosen.
    if (on) delete songs[id];
    return {
      selected: on ? s.selected.filter((x) => x !== id) : [...s.selected, id],
      options: { ...s.options, songs },
    };
  });
}

/** Adds an album to the sync, whole (`null`) or only these songs of it. */
export function addAlbum(id: string, songPaths: string[] | null) {
  set((s) => {
    const songs = { ...s.options.songs };
    if (songPaths) songs[id] = songPaths;
    else delete songs[id];
    return {
      selected: s.selected.includes(id) ? s.selected : [...s.selected, id],
      options: { ...s.options, songs },
    };
  });
}

export function clearSelected() {
  set((s) => ({ selected: [], options: { ...s.options, songs: {} } }));
}

export function setCoverChoice(albumId: string, source: CoverSource | null) {
  set((s) => {
    const covers = { ...s.options.covers };
    if (source) covers[albumId] = source;
    else delete covers[albumId];
    return { options: { ...s.options, covers } };
  });
}

/** Tag changes for copies that are not on the iPod yet; Sync applies them. */
export function addPendingEdits(paths: string[], edit: TagEdit) {
  set((s) => {
    const tagEdits = { ...s.options.tagEdits };
    for (const path of paths) tagEdits[path] = { ...tagEdits[path], ...edit };
    return { options: { ...s.options, tagEdits } };
  });
}

export function clearPendingEdits(paths: string[]) {
  set((s) => {
    const tagEdits = { ...s.options.tagEdits };
    for (const path of paths) delete tagEdits[path];
    return { options: { ...s.options, tagEdits } };
  });
}

export async function setCoverOptions(
  patch: Partial<Pick<SyncOptions, "writeCovers" | "overwriteCovers">>,
) {
  set((s) => ({
    options: { ...s.options, ...patch },
    settings: { ...s.settings, ...patch },
  }));
  try {
    await backend().invoke("save_settings", { settings: state.settings });
  } catch (error) {
    appendSessionLog(`Could not save settings: ${errorText(error)}`);
  }
}

/** Saves the "when an iPod is plugged in" choices. Automatic ejecting only follows automatic sync. */
export async function setAutoOptions(
  patch: Partial<Pick<Settings, "autoSync" | "autoEject" | "autoMount">>,
) {
  set((s) => {
    const next = { ...s.settings, ...patch };
    if (!next.autoSync) next.autoEject = false;
    return { settings: next };
  });
  try {
    await backend().invoke("save_settings", { settings: state.settings });
  } catch (error) {
    appendSessionLog(`Could not save settings: ${errorText(error)}`);
  }
}

/** Saves "Remember my choice" for songs the iPod cannot play, and the Save battery switch. */
export async function setConvertSettings(
  patch: Partial<Pick<Settings, "convertChoice" | "saveBattery">>,
) {
  set((s) => {
    const settings = { ...s.settings, ...patch };
    return {
      settings,
      options: {
        ...s.options,
        unplayable: settings.convertChoice ?? null,
        convertMode: settings.saveBattery ? "saveBattery" : "unplayable",
      },
    };
  });
  try {
    await backend().invoke("save_settings", { settings: state.settings });
  } catch (error) {
    appendSessionLog(`Could not save settings: ${errorText(error)}`);
  }
}

/**
 * Runs a write to the iPod (or the music folder) with a progress dialog: the counter, the time
 * left and Cancel. `run` gets the channel the backend reports progress on.
 */
export async function runTask<T>(
  title: string,
  run: (channel: EventChannel<SyncProgress>) => Promise<T>,
): Promise<T> {
  const channel = backend().createChannel<SyncProgress>();
  channel.onmessage = (progress) => set((s) => (s.task ? { task: { ...s.task, progress } } : {}));
  set({ task: { title, progress: null, cancelling: false } });
  try {
    return await run(channel);
  } finally {
    set({ task: null });
  }
}

/** The Cancel button of a running task: the backend stops after the current file. */
export function cancelTask() {
  set((s) => (s.task ? { task: { ...s.task, cancelling: true } } : {}));
  void backend().invoke("cancel_sync");
}

export type { UnplayableChoice };

export function recordBackup(backup: TagBackup | null) {
  set({ lastBackup: backup });
}

export async function ejectIpod() {
  const root = state.device?.root;
  if (!root) return;
  await backend().invoke("eject", { root });
  set({ device: null, ipod: null, ejected: true, deviceStatus: "absent", ipodScan: idleScan });
  void refreshSourceMarks();
}
