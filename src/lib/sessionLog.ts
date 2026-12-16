import { backend, backendAvailable } from "./backend";

// The Sync Log: every line Rust writes to ~/.local/share/podsync/logs arrives
// as a "log" event; lines from the GUI go through Rust so the file has them too.
let entries: string[] = [];
const listeners = new Set<() => void>();
let started = false;

export const getSessionLog = () => entries;

export function subscribeToSessionLog(listener: () => void) {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

function push(line: string) {
  entries = [...entries, line];
  for (const listener of listeners) listener();
}

/** Starts receiving log lines from the backend. */
export function startSessionLog() {
  if (started || !backendAvailable()) return;
  started = true;
  void backend().listen<{ line: string }>("log", ({ line }) => push(line));
}

export function appendSessionLog(message: string) {
  if (backendAvailable()) {
    backend()
      .invoke("log_line", { message })
      .catch(() => push(`[${new Date().toISOString()}] ${message}`));
  } else {
    push(`[${new Date().toISOString()}] ${message}`);
  }
}

export function resetSessionLog() {
  entries = [];
  started = false;
  for (const listener of listeners) listener();
}
