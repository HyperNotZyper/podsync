import React from "react";
import { backend } from "../lib/backend";
import type { UdisksStatus } from "../lib/types";

/** What udisks2 says about iPods (Linux). Asks again every few seconds while `poll` is on. */
export function useUdisks(poll: boolean): [UdisksStatus | null, () => void] {
  const [status, setStatus] = React.useState<UdisksStatus | null>(null);
  const refresh = React.useCallback(() => {
    backend()
      .invoke<UdisksStatus>("udisks_status")
      .then(setStatus)
      .catch(() => setStatus(null));
  }, []);
  React.useEffect(() => {
    refresh();
    if (!poll) return;
    const timer = setInterval(refresh, 3000);
    return () => clearInterval(timer);
  }, [poll, refresh]);
  return [status, refresh];
}
