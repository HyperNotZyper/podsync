import React from "react";
import appIcon from "../../assets/logo.svg";
import { backend, backendAvailable, errorText } from "../lib/backend";
import { EXTERNAL_URLS } from "../lib/externalUrls";
import type { AboutInfo } from "../lib/types";
import { Button } from "./ui/Button";
import { ExternalLink } from "./ui/ExternalLink";
import { Screen } from "./ui/Screen";

export function AboutScreen({ onDone }: { onDone: () => void }) {
  const [info, setInfo] = React.useState<AboutInfo | null>(null);
  const [error, setError] = React.useState<string | null>(null);

  React.useEffect(() => {
    if (!backendAvailable()) return;
    let cancelled = false;
    backend()
      .invoke<AboutInfo>("about")
      .then((value) => !cancelled && setInfo(value))
      .catch((reason: unknown) => !cancelled && setError(errorText(reason)));
    return () => {
      cancelled = true;
    };
  }, []);

  return (
    <Screen.Root aria-labelledby="about-title">
      <img className="mx-auto mb-4 size-20" src={appIcon} alt="" />
      <Screen.Title className="text-[22px] font-medium tracking-tight" id="about-title">
        PodSync
      </Screen.Title>
      <Screen.Description className="mt-1 text-[13px]">
        {info ? `Version ${info.version}` : (error ?? "Version …")}
      </Screen.Description>
      <div className="mx-auto mt-5 max-w-100 space-y-3 text-[13px] leading-6 text-body">
        <p>Puts music on an iPod Classic running RepriseOS with Folder Sync.</p>
        <p>
          PodSync is an unofficial companion tool for RepriseOS. It is not affiliated with or
          endorsed by the RepriseOS project, and it works with RepriseOS and its Folder Sync
          extension only.
        </p>
        <p>
          The UI style comes from the{" "}
          <ExternalLink href={EXTERNAL_URLS.installer}>RepriseOS Installer</ExternalLink>, which
          PodSync also reuses parts of the code of. Like it, PodSync is free software under the GNU
          General Public License v3.0. See also the{" "}
          <ExternalLink href={EXTERNAL_URLS.extensions}>RepriseOS extensions</ExternalLink>.
        </p>
        <p>
          Written by AI, tested and reviewed by the maintainer. Use at your own risk and back up
          your iPod.
        </p>
        <p>
          Source code and bug reports:{" "}
          <ExternalLink href={EXTERNAL_URLS.podsync}>github.com/HyperNotZyper/podsync</ExternalLink>
          .
        </p>
        <p>
          Licence: GPL-3.0. PodSync is unofficial: not affiliated with or endorsed by Apple,
          RepriseOS or Anthropic.
        </p>
        {info && <p className="break-all text-[12px]">Today’s log: {info.logFile}</p>}
      </div>
      {info && (
        <details className="mx-auto mt-5 max-w-135 text-left">
          <summary className="cursor-pointer rounded-sm px-2 py-1 text-[13px] text-body outline-none hover:text-ink focus-visible:ring-2 focus-visible:ring-focus/50">
            GNU General Public License v3.0
          </summary>
          <pre className="app-well mt-2 max-h-80 overflow-auto rounded-lg p-5 font-mono text-[12px] leading-[1.7] whitespace-pre-wrap text-body">
            {info.license}
          </pre>
        </details>
      )}
      <Screen.Actions className="mt-6">
        <Button.Root size="compact" intent="primary" onClick={onDone}>
          <Button.Label>Done</Button.Label>
        </Button.Root>
      </Screen.Actions>
    </Screen.Root>
  );
}
