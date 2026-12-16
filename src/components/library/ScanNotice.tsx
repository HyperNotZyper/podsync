import type { ScanState } from "../../lib/store";
import { CheckStatusIndicator } from "../ui/CheckList";

export function ScanNotice({ scan, what }: { scan: ScanState; what: string }) {
  if (scan.status === "scanning") {
    const p = scan.progress;
    return (
      <p role="status" className="flex items-center gap-2 py-3 text-[13px] text-body">
        <CheckStatusIndicator status="checking" />
        Reading {what}…
        {p ? ` ${p.done.toLocaleString("en-US")} of ${p.total.toLocaleString("en-US")}` : ""}
        {p?.file && <span className="truncate text-muted">{p.file}</span>}
      </p>
    );
  }
  if (scan.status === "error") {
    return (
      <p role="alert" className="py-3 text-[13px] text-error">
        {scan.error}
      </p>
    );
  }
  return null;
}
