import React from "react";
import { backend, errorText } from "../../lib/backend";
import { plural } from "../../lib/format";
import { useApp } from "../../lib/store";
import type { ExtensionStatus } from "../../lib/types";
import { ExternalLink } from "../ui/ExternalLink";

/**
 * One row per RepriseOS extension: installed or missing, and what needs it. PodSync only looks;
 * it installs nothing. With PODSYNC_SIMULATE_MISSING_EXTENSIONS set, a yellow banner says so.
 */
export function ExtensionsPanel() {
  const { device, ipod } = useApp();
  const [status, setStatus] = React.useState<ExtensionStatus | null>(null);
  const [error, setError] = React.useState<string | null>(null);
  const root = device?.root;

  React.useEffect(() => {
    if (!root || !ipod || ipod.root !== root) {
      setStatus(null);
      return;
    }
    let cancelled = false;
    backend()
      .invoke<ExtensionStatus>("extension_status", { root })
      .then((value) => !cancelled && setStatus(value))
      .catch((e: unknown) => !cancelled && setError(errorText(e)));
    return () => {
      cancelled = true;
    };
  }, [root, ipod]);

  if (error) {
    return (
      <p role="alert" className="px-2 text-[13px] text-error">
        {error}
      </p>
    );
  }
  if (!status) return null;
  const simulated = status.simulation.missing;
  const codecMissing = status.rows.some((r) => r.id === "codec" && !r.installed);
  const formatInstalled = status.rows.some(
    (r) => r.id !== "codec" && r.id !== "folder-sync" && r.installed,
  );
  const missingWithSongs = status.rows.filter(
    (r) => !r.installed && r.songs > 0 && r.id !== "codec",
  );
  return (
    <div>
      {simulated.length > 0 && (
        <p
          role="status"
          className="mb-2 rounded-md bg-warning/15 px-3 py-2 text-[13px] text-warning"
        >
          Simulating missing extensions: {simulated.join(", ")}. Nothing on the iPod was changed.
        </p>
      )}
      <ul className="app-well divide-y divide-line text-[13px]" aria-label="RepriseOS extensions">
        {status.rows.map((row) => (
          <li key={row.id} className="flex items-start gap-3 px-4 py-2.5">
            <span className="min-w-0 flex-1">
              <strong className="font-medium">{row.name}</strong>
              <span className="block text-[12px] text-body">
                {row.neededFor}
                {row.songs > 0 && ` · ${plural(row.songs, "song")} here`}
              </span>
            </span>
            <span
              className={row.installed ? "text-body" : "font-medium text-warning"}
              data-extension={row.id}
            >
              {row.installed ? "Installed" : "Missing"}
              {row.simulated && " (simulated)"}
            </span>
          </li>
        ))}
      </ul>
      {missingWithSongs.map((row) => (
        <p key={row.id} role="alert" className="mt-2 px-2 text-[13px] text-warning">
          {plural(row.songs, "song")} need the {row.name} extension, which is not installed.
        </p>
      ))}
      {codecMissing && formatInstalled && (
        <p role="alert" className="mt-2 px-2 text-[13px] text-warning">
          Codec is missing although a format extension is installed; those formats cannot play
          without it.
        </p>
      )}
      <p className="mt-2 px-2 text-[12px] text-body">
        PodSync installs nothing. Get missing extensions from{" "}
        <ExternalLink href="https://repriseos.com">repriseos.com</ExternalLink> and install them
        with the RepriseOS Installer.
      </p>
    </div>
  );
}
