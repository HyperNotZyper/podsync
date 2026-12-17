import React from "react";
import { useUdisks } from "../../hooks/useUdisks";
import { errorText } from "../../lib/backend";
import { ejectIpod, useApp } from "../../lib/store";
import { Button } from "../ui/Button";

/**
 * Eject for the iPod card at the top of the Device screen. Goes through udisks2 without root.
 * Disabled while a write is running (the backend refuses then as well); an error says why.
 */
export function EjectButton() {
  const { task } = useApp();
  const [busy, setBusy] = React.useState(false);
  const [error, setError] = React.useState<string | null>(null);
  const [udisks] = useUdisks(false);

  // Linux without udisks2: no button, a short hint instead.
  if (udisks?.supported && !udisks.available) {
    return (
      <p className="max-w-64 text-[12px] text-body">
        Install and start udisks2 to eject the iPod from PodSync, or eject it with your file
        manager.
      </p>
    );
  }
  const working = task !== null;
  return (
    <div className="flex shrink-0 flex-col items-start gap-1 sm:items-end">
      <Button.Root
        size="compact"
        aria-label="Eject iPod"
        disabled={busy || working}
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
        {busy ? "Ejecting…" : "Eject"}
      </Button.Root>
      {working && (
        <p className="max-w-56 text-[12px] text-body sm:text-right">
          Wait until “{task.title}” has finished.
        </p>
      )}
      {error && (
        <p role="alert" className="max-w-64 text-[12px] text-error sm:text-right">
          {error}
        </p>
      )}
    </div>
  );
}
