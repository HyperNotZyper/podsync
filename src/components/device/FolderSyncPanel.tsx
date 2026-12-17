import React from "react";
import { backend, errorText } from "../../lib/backend";
import { NO_LOG } from "../../lib/coverText";
import { useApp } from "../../lib/store";
import type { CoverAsk, FolderSyncLog } from "../../lib/types";
import { CoverFixSheet } from "../library/CoverFixSheet";
import { Button } from "../ui/Button";

/**
 * "Last Folder Sync run": what Reprise/FolderSync.log says. The log has no times, so nothing is
 * compared with the time on this computer.
 */
export function FolderSyncPanel() {
  const { ipod, device } = useApp();
  const [log, setLog] = React.useState<FolderSyncLog | null>(null);
  const [error, setError] = React.useState<string | null>(null);
  const [fix, setFix] = React.useState<CoverAsk[] | null>(null);
  const [notice, setNotice] = React.useState<string | null>(null);

  const read = React.useCallback(async (ack: boolean) => {
    setError(null);
    try {
      setLog(await backend().invoke<FolderSyncLog>("folder_sync_log", { ack }));
    } catch (e) {
      setError(errorText(e));
    }
  }, []);

  React.useEffect(() => {
    if (ipod) void read(false);
  }, [ipod, read]);

  const albumOf = (folder: string | null) =>
    folder ? ipod?.albums.find((a) => a.folder?.toLowerCase() === folder.toLowerCase()) : undefined;

  return (
    <div className="space-y-2 px-2 text-[13px]">
      <p className="text-body">From the last Folder Sync run.</p>
      {error && (
        <p role="alert" className="text-error">
          {error}
        </p>
      )}
      {log && !log.found && <p className="text-body">{NO_LOG}</p>}
      {log?.found && (
        <>
          <p>
            {log.ok === null
              ? "The log has no result line."
              : log.ok
                ? "The last run finished OK."
                : `The last run failed (result ${log.result}).`}
            {log.toParse !== null && ` Items read: ${log.toParse}.`}
          </p>
          {log.rejected.length > 0 ? (
            <div>
              <p className="font-medium">Covers the iPod rejected ({log.rejected.length}):</p>
              <ul aria-label="Rejected covers" className="mt-1 space-y-1">
                {log.rejected.map((r) => {
                  const album = albumOf(r.folder);
                  return (
                    <li key={r.path} className="flex items-center gap-3">
                      <span className="min-w-0 flex-1 truncate">
                        {album ? album.title : (r.folder ?? r.path)}{" "}
                        <span className="text-muted">{r.path}</span>
                      </span>
                      {album && (
                        <Button.Root
                          size="compact"
                          className="h-8 px-3 text-[12px]"
                          onClick={() => setFix([{ albumId: album.id, force: true }])}
                        >
                          Fix cover
                        </Button.Root>
                      )}
                    </li>
                  );
                })}
              </ul>
            </div>
          ) : (
            <p className="text-body">The iPod rejected no covers in the last run.</p>
          )}
          <details>
            <summary className="cursor-pointer select-none text-muted hover:text-ink">
              Raw log
            </summary>
            <pre className="mt-1 max-h-48 overflow-auto font-mono text-[11.5px] leading-5">
              {log.raw.join("\n")}
            </pre>
          </details>
        </>
      )}
      {notice && (
        <p role="status" className="text-ink">
          {notice}
        </p>
      )}
      <Button.Root size="compact" disabled={!device} onClick={() => void read(true)}>
        Check Folder Sync log
      </Button.Root>
      {fix && (
        <CoverFixSheet
          title="Fix cover"
          asks={fix}
          onClose={() => setFix(null)}
          onDone={(m) => {
            setFix(null);
            setNotice(m);
            void read(false);
          }}
        />
      )}
    </div>
  );
}
