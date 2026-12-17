import React from "react";
import { backend, errorText } from "../../lib/backend";
import { EXTERNAL_URLS } from "../../lib/externalUrls";
import { plural } from "../../lib/format";
import { useApp } from "../../lib/store";
import type { ExtensionStatus } from "../../lib/types";
import { ExternalLink } from "../ui/ExternalLink";

/**
 * One row per RepriseOS extension: installed or missing, and what needs it. PodSync only looks;
 * it installs nothing. With PODSYNC_SIMULATE_MISSING_EXTENSIONS set, a yellow banner says so.
 */
export function ExtensionsPanel() {
  const { device, ipod, source } = useApp();
  const [status, setStatus] = React.useState<ExtensionStatus | null>(null);
  const [error, setError] = React.useState<string | null>(null);
  const root = device?.root;

  // biome-ignore lint/correctness/useExhaustiveDependencies: a new scan of the music folder changes the counts
  React.useEffect(() => {
    if (!root || !ipod || ipod.root !== root) {
      setStatus(null);
      return;
    }
    // Never keep numbers of the previous device or scan while the new ones are counted.
    setStatus(null);
    let cancelled = false;
    backend()
      .invoke<ExtensionStatus>("extension_status", { root })
      .then((value) => !cancelled && setStatus(value))
      .catch((e: unknown) => !cancelled && setError(errorText(e)));
    return () => {
      cancelled = true;
    };
  }, [root, ipod, source]);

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
    (r) => !r.installed && r.onIpod > 0 && r.id !== "codec",
  );
  const onlyMusic = status.rows.filter(
    (r) => !r.installed && r.onIpod === 0 && r.inMusic > 0 && r.id !== "codec",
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
                {row.id !== "folder-sync" && (
                  <>
                    {` · ${row.onIpod} on this iPod`}
                    {status.musicScanned && ` · ${row.inMusic} in your music folder`}
                  </>
                )}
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
          {plural(row.onIpod, "song")} on this iPod need the {row.name} extension, which is not
          installed; they stay at 0:00.
        </p>
      ))}
      {onlyMusic.map((row) => (
        <p key={row.id} role="status" className="mt-2 px-2 text-[13px] text-body">
          {plural(row.inMusic, "song")} in your music folder need the {row.name} extension, which is
          not installed. No song on this iPod needs it yet; it would be a problem if you sync them.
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
        <ExternalLink href={EXTERNAL_URLS.repriseos}>repriseos.com</ExternalLink> and install them
        with the RepriseOS Installer.
      </p>
    </div>
  );
}
