import React from "react";
import { backend, errorText } from "../../lib/backend";
import { appendSessionLog } from "../../lib/sessionLog";
import { scanIpod, useApp } from "../../lib/store";
import type { Check } from "../../lib/types";
import { Button } from "../ui/Button";
import { CheckList, CheckStatusIndicator } from "../ui/CheckList";
import { ConfirmSheet } from "../ui/ConfirmSheet";
import { ExternalLink } from "../ui/ExternalLink";

export function DeviceChecks({ onOpenLibraryIssues }: { onOpenLibraryIssues: () => void }) {
  const { device, ipod, ipodScan } = useApp();
  const [checks, setChecks] = React.useState<Check[] | null>(null);
  const [error, setError] = React.useState<string | null>(null);
  const [confirm, setConfirm] = React.useState<Check | null>(null);
  const [running, setRunning] = React.useState<string | null>(null);
  const root = device?.root;

  React.useEffect(() => {
    if (!root || !ipod || ipod.root !== root) {
      setChecks(null);
      return;
    }
    let cancelled = false;
    backend()
      .invoke<Check[]>("device_checks", { root })
      .then((value) => !cancelled && setChecks(value))
      .catch((e: unknown) => !cancelled && setError(errorText(e)));
    return () => {
      cancelled = true;
    };
  }, [root, ipod]);

  async function runFix(check: Check) {
    if (!root || !check.fix) return;
    if (check.fix.action === "open-library-issues") {
      onOpenLibraryIssues();
      return;
    }
    setRunning(check.id);
    setError(null);
    try {
      const message = await backend().invoke<string>("run_fix", { root, action: check.fix.action });
      appendSessionLog(message);
    } catch (e) {
      setError(errorText(e));
    } finally {
      setRunning(null);
      await scanIpod();
    }
  }

  if (!checks) {
    return (
      <p
        role="status"
        className="flex items-center justify-center gap-2 py-8 text-[13px] text-body"
      >
        <CheckStatusIndicator status="checking" />
        {ipodScan.status === "scanning"
          ? `Reading the iPod… ${ipodScan.progress ? `${ipodScan.progress.done} of ${ipodScan.progress.total}` : ""}`
          : "Checking the iPod…"}
      </p>
    );
  }

  return (
    <>
      {error && (
        <p role="alert" className="mb-3 text-[13px] text-error">
          {error}
        </p>
      )}
      <CheckList.Root aria-label="Health checks">
        {checks.map((check) => (
          <CheckList.Item key={check.id} status={running === check.id ? "checking" : check.status}>
            <div className="min-w-0 flex-1">
              <div className="flex items-start gap-3">
                <div className="min-w-0 flex-1">
                  <CheckList.Label>{check.title}</CheckList.Label>
                  <p className="text-[12.5px] leading-5 text-body">{check.summary}</p>
                </div>
                {check.id === "extensions" && check.status === "warning" && (
                  <ExternalLink
                    href="https://github.com/RepriseOS/installer/releases"
                    className="shrink-0 text-[12px] text-focus"
                  >
                    Get the RepriseOS Installer
                  </ExternalLink>
                )}
                {check.fix && (
                  <Button.Root
                    size="compact"
                    className="h-8 min-w-16 shrink-0 px-3.5 text-[12px]"
                    disabled={
                      running !== null || ipodScan.status === "scanning" || device?.readOnly
                    }
                    onClick={() => (check.fix?.confirm ? setConfirm(check) : void runFix(check))}
                  >
                    {check.fix.label === "Fix in Library" ? check.fix.label : "Fix"}
                  </Button.Root>
                )}
              </div>
              <details className="mt-1 text-[12px] text-body">
                <summary className="cursor-pointer select-none text-muted hover:text-ink">
                  Details
                </summary>
                <p className="mt-1 leading-5">{check.detail}</p>
                {check.items.length > 0 && (
                  <ul className="mt-1.5 max-h-36 overflow-auto font-mono text-[11.5px] leading-5">
                    {check.items.map((item) => (
                      <li key={item}>{item}</li>
                    ))}
                  </ul>
                )}
              </details>
            </div>
          </CheckList.Item>
        ))}
      </CheckList.Root>
      {confirm?.fix && (
        <ConfirmSheet
          title={confirm.fix.label}
          message={confirm.fix.confirm}
          confirmLabel={confirm.fix.label}
          onConfirm={() => runFix(confirm)}
          onClose={() => setConfirm(null)}
        />
      )}
    </>
  );
}
