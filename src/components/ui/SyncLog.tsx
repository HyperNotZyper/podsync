// The installation log panel of the RepriseOS Installer (GPL-3.0), as the Sync Log.
import { Button as BaseButton } from "@base-ui/react/button";
import React from "react";

import { backend, backendAvailable } from "../../lib/backend";
import { getSessionLog, subscribeToSessionLog } from "../../lib/sessionLog";

const SyncLog: React.FC = () => {
  const entries = React.useSyncExternalStore(subscribeToSessionLog, getSessionLog);
  const [open, setOpen] = React.useState(false);
  const [copyStatus, setCopyStatus] = React.useState("Copy log");
  const scrollRef = React.useRef<HTMLPreElement>(null);
  const triggerRef = React.useRef<HTMLButtonElement>(null);
  const followLogRef = React.useRef(true);
  const panelId = React.useId();
  const logText = React.useMemo(() => entries.join("\n"), [entries]);
  const close = React.useCallback(() => {
    setOpen(false);
    triggerRef.current?.focus({ preventScroll: true });
  }, []);

  React.useEffect(() => {
    if (!open) return;
    scrollRef.current?.focus({ preventScroll: true });
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape" && !document.querySelector("dialog[open]")) {
        event.preventDefault();
        close();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [open, close]);

  React.useLayoutEffect(() => {
    if (open && logText && followLogRef.current && scrollRef.current) {
      scrollRef.current.scrollTop = scrollRef.current.scrollHeight;
    }
  }, [open, logText]);

  React.useEffect(() => {
    if (copyStatus === "Copy log") return;
    const timeout = window.setTimeout(() => setCopyStatus("Copy log"), 2000);
    return () => window.clearTimeout(timeout);
  }, [copyStatus]);

  const copyLog = async () => {
    try {
      await navigator.clipboard.writeText(logText);
      setCopyStatus("Copied");
    } catch {
      setCopyStatus("Select log to copy");
    }
  };

  return (
    <React.Fragment>
      <BaseButton
        ref={triggerRef}
        aria-expanded={open}
        aria-controls={panelId}
        onClick={() => setOpen((previous) => !previous)}
        className="footer-link justify-self-start"
      >
        <svg
          aria-hidden="true"
          width="16"
          viewBox="0 0 20 16"
          fill="none"
          stroke="currentColor"
          strokeWidth="1.4"
        >
          <rect x="1" y="1" width="18" height="14" rx="2" />
          <path d="M4 5L7 8L4 11M9 11H15" />
        </svg>
        Sync Log
      </BaseButton>
      <div className="pointer-events-none absolute inset-x-0 bottom-10 z-40 h-[min(45dvh,26rem)] overflow-clip">
        <section
          id={panelId}
          aria-label="Sync log"
          aria-hidden={!open}
          inert={!open}
          className="sync-log flex h-full flex-col overflow-hidden text-left motion-safe:transition-transform motion-safe:duration-200 motion-safe:ease-out aria-hidden:translate-y-full aria-[hidden=false]:pointer-events-auto"
        >
          <div className="sync-log-toolbar flex min-h-11 shrink-0 items-center justify-end gap-3 px-4">
            <span className="mr-auto text-sm font-medium">Sync Log</span>
            {backendAvailable() && (
              <BaseButton
                onClick={() => void backend().invoke("open_log_folder")}
                className="glass-button glass-button-neutral rounded-md border border-line px-3 py-1 text-[11px] text-ink outline-none focus-visible:ring-2 focus-visible:ring-focus/50"
              >
                Open log folder
              </BaseButton>
            )}
            <BaseButton
              onClick={copyLog}
              disabled={!entries.length}
              className="glass-button glass-button-neutral rounded-md border border-line px-3 py-1 text-[11px] text-ink outline-none focus-visible:ring-2 focus-visible:ring-focus/50 disabled:opacity-50"
            >
              {copyStatus}
            </BaseButton>
            <BaseButton onClick={close} aria-label="Close sync log" className="footer-link p-1">
              ✕
            </BaseButton>
          </div>
          <pre
            ref={scrollRef}
            role="log"
            aria-live="off"
            // biome-ignore lint/a11y/noNoninteractiveTabindex: Allow keyboard scrolling in the log.
            tabIndex={0}
            aria-label="Everything PodSync did this session"
            className="sync-log-content min-h-0 flex-1 overflow-auto whitespace-pre-wrap break-words px-5 py-3 font-mono text-[11px] leading-6 text-body outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-focus/50"
            onScroll={(event) => {
              const { scrollHeight, scrollTop, clientHeight } = event.currentTarget;
              followLogRef.current = scrollHeight - scrollTop - clientHeight < 24;
            }}
          >
            {logText || "No events recorded yet."}
          </pre>
          <span className="sr-only" role="status">
            {copyStatus === "Copy log" ? "" : copyStatus}
          </span>
        </section>
      </div>
    </React.Fragment>
  );
};

export { SyncLog };
