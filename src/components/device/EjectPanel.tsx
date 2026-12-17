import React from "react";
import { useUdisks } from "../../hooks/useUdisks";
import { errorText } from "../../lib/backend";
import { ejectIpod, useApp } from "../../lib/store";
import { Button } from "../ui/Button";

/** "Eject safely", also used after a sync. */
export function EjectPanel({ compact = false }: { compact?: boolean }) {
  const { device, ejected } = useApp();
  const [busy, setBusy] = React.useState(false);
  const [error, setError] = React.useState<string | null>(null);
  const [udisks] = useUdisks(false);

  if (ejected && !device) {
    return (
      <p role="status" className="text-[13px] text-ok">
        <strong className="font-medium">Safe to unplug the iPod.</strong> Folder Sync may now import
        your changes; wait until the iPod shows its normal menu.
      </p>
    );
  }
  if (!device) return null;
  // Linux without udisks2: no Eject button, a short hint instead.
  if (udisks?.supported && !udisks.available) {
    return (
      <p className="text-[12.5px] text-body">
        Install and start udisks2 to eject the iPod from PodSync, or eject it with your file
        manager.
      </p>
    );
  }
  return (
    <div className={compact ? "" : "text-center"}>
      <Button.Root
        intent="primary"
        className={compact ? "" : "h-9 px-8 text-[14px]"}
        disabled={busy}
        onClick={async () => {
          setBusy(true);
          setError(null);
          try {
            await ejectIpod();
          } catch (e) {
            setError(errorText(e));
          } finally {
            setBusy(false);
          }
        }}
      >
        {busy ? "Ejecting…" : "Eject safely"}
      </Button.Root>
      <p className="mt-2 text-[12px] text-body">
        After ejecting, Folder Sync imports the music on the iPod. You can also start it with
        Settings › Folder Sync.
      </p>
      {error && (
        <p role="alert" className="mt-2 text-[12px] text-error">
          {error}
        </p>
      )}
    </div>
  );
}
