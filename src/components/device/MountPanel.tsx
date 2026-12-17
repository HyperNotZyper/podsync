import React from "react";
import { useUdisks } from "../../hooks/useUdisks";
import { backend, errorText } from "../../lib/backend";
import { appendSessionLog } from "../../lib/sessionLog";
import { Button } from "../ui/Button";

/**
 * Linux: an iPod that is plugged in but not mounted. Mount goes through udisks2 on the system
 * bus (no sudo, no pkexec). Without udisks2 there is no button, only a short hint.
 */
export function MountPanel({ ejected = false }: { ejected?: boolean }) {
  const [status, refresh] = useUdisks(true);
  const [busy, setBusy] = React.useState<string | null>(null);
  const [error, setError] = React.useState<string | null>(null);
  if (!status?.supported) return null;
  if (!status.available) {
    return (
      <p className="max-w-112 text-[12.5px] text-body">
        {status.hint ?? "Install and start udisks2 to let PodSync mount and eject the iPod."}
      </p>
    );
  }
  const waiting = status.ipods.filter((i) => i.mountedAt === null);
  if (ejected && waiting.length === 0) {
    return <p className="text-[12.5px] text-body">iPod disconnected.</p>;
  }
  return (
    <div className="space-y-2">
      {waiting.map((ipod) => (
        <div key={ipod.drive} className="flex flex-col items-center gap-2">
          <p className="text-[14px] font-medium">
            {ipod.model || "iPod"}: iPod found but not mounted
          </p>
          {ipod.device ? (
            <Button.Root
              size="compact"
              intent="primary"
              disabled={busy !== null}
              onClick={async () => {
                setBusy(ipod.drive);
                setError(null);
                try {
                  const at = await backend().invoke<string>("mount_ipod_now", {
                    drive: ipod.drive,
                  });
                  appendSessionLog(`Mounted the iPod at ${at}.`);
                } catch (e) {
                  setError(errorText(e));
                } finally {
                  setBusy(null);
                  refresh();
                }
              }}
            >
              {busy === ipod.drive ? "Mounting…" : "Mount"}
            </Button.Root>
          ) : (
            <p className="max-w-112 text-[12.5px] text-body">
              PodSync cannot tell which partition holds the music, so it mounts nothing. Mount the
              iPod with your file manager.
            </p>
          )}
        </div>
      ))}
      {error && (
        <p role="alert" className="max-w-112 text-[12.5px] text-error">
          {error}
        </p>
      )}
    </div>
  );
}
