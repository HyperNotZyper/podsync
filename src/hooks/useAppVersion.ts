import React from "react";
import { backend } from "../lib/backend";
import type { AboutInfo } from "../lib/types";

/** The version of the running app, from its own metadata (never a constant in the front end). */
export function useAppVersion(): string | null {
  const [version, setVersion] = React.useState<string | null>(null);
  React.useEffect(() => {
    let cancelled = false;
    backend()
      .invoke<AboutInfo>("about")
      .then((info) => !cancelled && setVersion(info.version))
      .catch(() => undefined);
    return () => {
      cancelled = true;
    };
  }, []);
  return version;
}
