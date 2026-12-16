import { Channel, isTauri, invoke as nativeInvoke } from "@tauri-apps/api/core";
import { listen as nativeListen } from "@tauri-apps/api/event";

export interface EventChannel<T> {
  onmessage: (message: T) => void;
}

/** What the screens need from the Rust side; tests and the browser preview use a mock. */
export interface Backend {
  invoke<T>(command: string, args?: Record<string, unknown>): Promise<T>;
  createChannel<T>(): EventChannel<T>;
  listen<T>(event: string, handler: (payload: T) => void): Promise<() => void>;
  pickFolder(title: string): Promise<string | null>;
  pickImage(title: string): Promise<string | null>;
  openUrl(url: string): Promise<void>;
}

const native: Backend = {
  invoke: (command, args) => nativeInvoke(command, args),
  createChannel: <T>() => new Channel<T>(),
  listen: async <T>(event: string, handler: (payload: T) => void) => {
    const stop = await nativeListen<T>(event, (e) => handler(e.payload));
    return stop;
  },
  async pickFolder(title) {
    const { open } = await import("@tauri-apps/plugin-dialog");
    const picked = await open({ directory: true, title });
    return typeof picked === "string" ? picked : null;
  },
  async pickImage(title) {
    const { open } = await import("@tauri-apps/plugin-dialog");
    const picked = await open({
      title,
      filters: [{ name: "Images", extensions: ["jpg", "jpeg", "png"] }],
    });
    return typeof picked === "string" ? picked : null;
  },
  async openUrl(url) {
    const { openUrl } = await import("@tauri-apps/plugin-opener");
    await openUrl(url);
  },
};

let override: Backend | null = null;

/** Replaces the Rust backend, for tests and the browser preview. */
export function setBackend(backend: Backend | null) {
  override = backend;
}

export function backend(): Backend {
  if (override) return override;
  if (isTauri()) return native;
  throw new Error("Open PodSync as a desktop app.");
}

export function backendAvailable() {
  return override !== null || isTauri();
}

export function errorText(error: unknown): string {
  if (typeof error === "string") return error;
  if (error instanceof Error) return error.message;
  return String(error);
}
