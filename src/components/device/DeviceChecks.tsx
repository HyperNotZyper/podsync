import React from "react";
import { backend, errorText } from "../../lib/backend";
import { EXTERNAL_URLS } from "../../lib/externalUrls";
import { appendSessionLog } from "../../lib/sessionLog";
import { scanIpod, useApp } from "../../lib/store";
import type { Check, CheckFix, SyncProgress } from "../../lib/types";
import { Button } from "../ui/Button";
import { CheckList, CheckStatusIndicator } from "../ui/CheckList";
import { ConfirmSheet } from "../ui/ConfirmSheet";
import { ExternalLink } from "../ui/ExternalLink";
import { TaskProgress } from "../ui/TaskProgress";

export function DeviceChecks({
  onOpenLibraryIssues,
  onOpenCoverCheck,
}: {
  onOpenLibraryIssues: () => void;
  onOpenCoverCheck: () => void;
}) {
  const { device, ipod, ipodScan, source } = useApp();
  const [checks, setChecks] = React.useState<Check[] | null>(null);
  const [error, setError] = React.useState<string | null>(null);
  const [confirm, setConfirm] = React.useState<{ check: Check; fix: CheckFix } | null>(null);
  const [converting, setConverting] = React.useState<SyncProgress | null>(null);
  const [running, setRunning] = React.useState<string | null>(null);
  const root = device?.root;

  // biome-ignore lint/correctness/useExhaustiveDependencies: a new scan of the music folder changes the counts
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
  }, [root, ipod, source]);

  async function runFix(check: Check, fix: CheckFix | null = check.fix) {
    if (!root || !fix) return;
    if (fix.action === "open-library-issues") {
      onOpenLibraryIssues();
      return;
    }
    if (fix.action === "open-cover-check") {
      onOpenCoverCheck();
      return;
    }
    setRunning(check.id);
    setError(null);
    try {
      let message: string;
      if (fix.action === "convert-unplayable") {
        // Converting takes a while: it reports its progress and can be cancelled.
        const channel = backend().createChannel<SyncProgress>();
        channel.onmessage = setConverting;
        message = await backend().invoke<string>("convert_unplayable", {
          root,
          onProgress: channel,
        });
      } else {
        message = await backend().invoke<string>("run_fix", { root, action: fix.action });
      }
      appendSessionLog(message);
    } catch (e) {
      setError(errorText(e));
    } finally {
      setRunning(null);
      setConverting(null);
      await scanIpod();
    }
  }

  function fixButton(check: Check, fix: CheckFix) {
    const named = check.id === "unplayable" || check.id === "track-numbers";
    return (
      <Button.Root
        key={fix.action}
        size="compact"
        className="h-8 min-w-16 shrink-0 px-3.5 text-[12px]"
        disabled={running !== null || ipodScan.status === "scanning" || device?.readOnly}
        onClick={() => (fix.confirm ? setConfirm({ check, fix }) : void runFix(check, fix))}
      >
        {fix.label === "Fix in Library" || fix.action === "open-cover-check" || named
          ? fix.label
          : "Fix"}
      </Button.Root>
    );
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
                  {running === check.id && converting && (
                    <TaskProgress
                      name="Converting songs"
                      progress={converting}
                      onCancel={() => void backend().invoke("cancel_sync")}
                    />
                  )}
                </div>
                {check.id === "extensions" && check.status === "warning" && (
                  <ExternalLink
                    href={EXTERNAL_URLS.installerReleases}
                    className="shrink-0 text-[12px] text-focus"
                  >
                    Get the RepriseOS Installer
                  </ExternalLink>
                )}
                {check.fix && fixButton(check, check.fix)}
                {(check.moreFixes ?? []).map((fix) => fixButton(check, fix))}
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
      {confirm && (
        <ConfirmSheet
          title={confirm.fix.label}
          message={confirm.fix.confirm}
          confirmLabel={confirm.fix.label}
          danger={confirm.fix.action === "remove-unplayable"}
          onConfirm={() => runFix(confirm.check, confirm.fix)}
          onClose={() => setConfirm(null)}
        />
      )}
    </>
  );
}
