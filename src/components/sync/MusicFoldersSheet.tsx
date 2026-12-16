import React from "react";
import { backend } from "../../lib/backend";
import { formatBytes, plural, shortPath } from "../../lib/format";
import { closeFolderChoice, scanSources, useApp } from "../../lib/store";
import { Button } from "../ui/Button";
import { CheckStatusIndicator } from "../ui/CheckList";
import { Sheet } from "../ui/Sheet";

interface Row {
  path: string;
  label: string;
  files?: number;
  bytes?: number;
  truncated?: boolean;
}

/** The music folders: what was found in the usual places, what is chosen now, and any folder by hand. */
export function MusicFoldersSheet() {
  const { folderChoice, settings } = useApp();
  const [picked, setPicked] = React.useState<string[] | null>(null);
  const [added, setAdded] = React.useState<string[]>([]);

  const rows: Row[] = [...folderChoice.candidates];
  for (const path of [...settings.sourceDirs, ...added]) {
    if (!rows.some((r) => r.path === path)) rows.push({ path, label: "Chosen folder" });
  }
  // First start: offer the system's music folder; later: what is chosen now.
  const initial = settings.sourceDirs.length
    ? settings.sourceDirs
    : folderChoice.candidates.slice(0, 1).map((c) => c.path);
  const chosen = picked ?? initial;

  function toggle(path: string) {
    setPicked(chosen.includes(path) ? chosen.filter((p) => p !== path) : [...chosen, path]);
  }

  async function addFolder() {
    const folder = await backend().pickFolder("Add a music folder");
    if (!folder) return;
    setAdded((a) => (a.includes(folder) ? a : [...a, folder]));
    setPicked((p) => {
      const list = p ?? initial;
      return list.includes(folder) ? list : [...list, folder];
    });
  }

  return (
    <Sheet label="Music folders" onDismiss={closeFolderChoice}>
      {(close) => (
        <div className="w-[38rem] max-w-full text-left">
          <h2 className="text-center text-[19px] font-medium tracking-tight">
            Where is your music?
          </h2>
          <p className="mt-1 text-center text-[13px] text-body">
            Choose one or more folders. PodSync only reads them, and watches them for new albums.
          </p>
          <div className="app-well mt-4 max-h-[46vh] overflow-auto">
            {folderChoice.status === "searching" && (
              <p
                role="status"
                className="flex items-center justify-center gap-2 px-4 py-5 text-[13px] text-body"
              >
                <CheckStatusIndicator status="checking" /> Looking in the usual places…
              </p>
            )}
            <ul aria-label="Music folders" className="divide-y divide-line">
              {rows.map((row) => (
                <li key={row.path}>
                  <label className="flex cursor-pointer items-start gap-3 px-4 py-2.5">
                    <input
                      type="checkbox"
                      className="app-checkbox mt-1"
                      checked={chosen.includes(row.path)}
                      onChange={() => toggle(row.path)}
                    />
                    <span className="min-w-0 flex-1">
                      <span className="block truncate font-mono text-[12px]" title={row.path}>
                        {shortPath(row.path)}
                      </span>
                      <span className="block text-[12px] text-body">
                        {row.label}
                        {row.files !== undefined &&
                          ` · ${row.truncated ? "more than " : ""}${plural(row.files, "music file")} · ${formatBytes(row.bytes ?? 0)}`}
                      </span>
                    </span>
                  </label>
                </li>
              ))}
            </ul>
            {folderChoice.status === "ready" && rows.length === 0 && (
              <p className="px-4 py-5 text-center text-[13px] text-body">
                No music found in the usual places. Add the folder yourself.
              </p>
            )}
          </div>
          <div className="mt-5 flex items-center justify-between gap-3">
            <Button.Root size="compact" onClick={() => void addFolder()}>
              Add folder…
            </Button.Root>
            <div className="flex gap-3">
              <Button.Root size="compact" onClick={close}>
                Cancel
              </Button.Root>
              <Button.Root
                size="compact"
                intent="primary"
                disabled={chosen.length === 0}
                onClick={() => {
                  void scanSources(chosen);
                  close();
                }}
              >
                Use {plural(chosen.length, "folder")}
              </Button.Root>
            </div>
          </div>
        </div>
      )}
    </Sheet>
  );
}
