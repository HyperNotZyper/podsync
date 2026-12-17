import type React from "react";
import { useState } from "react";
import { backend, backendAvailable } from "../../lib/backend";
import { cn } from "../../lib/cn";
import { isAllowedExternalUrl } from "../../lib/externalUrls";
import { appendSessionLog } from "../../lib/sessionLog";

interface IExternalLinkProps extends Omit<React.ComponentProps<"a">, "href"> {
  /** A fixed constant from `EXTERNAL_URLS`, never data from tags, file names or logs. */
  href: string;
}

/** Opens in the system browser instead of the app window. Refuses anything outside the allowlist. */
export const ExternalLink: React.FC<IExternalLinkProps> = ({
  href,
  className,
  children,
  ...props
}) => {
  const [failed, setFailed] = useState(false);
  const [copied, setCopied] = useState(false);
  return (
    <>
      <a
        href={isAllowedExternalUrl(href) ? href : undefined}
        target="_blank"
        rel="noopener noreferrer"
        className={cn(
          "rounded-sm underline decoration-current/50 underline-offset-4 outline-none hover:text-ink focus-visible:ring-2 focus-visible:ring-focus/50",
          className,
        )}
        onClick={(event) => {
          event.stopPropagation();
          event.preventDefault();
          if (!isAllowedExternalUrl(href)) {
            appendSessionLog(`Refused to open a link that is not allowed: ${href}`);
            return;
          }
          if (!backendAvailable()) {
            window.open(href, "_blank", "noopener,noreferrer");
            return;
          }
          setFailed(false);
          backend()
            .openUrl(href)
            .catch((error: unknown) => {
              appendSessionLog(`Could not open ${href}: ${String(error)}`);
              setFailed(true);
            });
        }}
        {...props}
      >
        {children}
      </a>
      {failed && (
        <span
          role="alert"
          className="mt-1 flex flex-wrap items-center gap-2 text-[12px] text-warning"
        >
          Could not open the link. Copy it instead:
          <code className="break-all text-body">{href}</code>
          <button
            type="button"
            className="rounded-sm underline outline-none hover:text-ink focus-visible:ring-2 focus-visible:ring-focus/50"
            onClick={(event) => {
              event.stopPropagation();
              void navigator.clipboard
                .writeText(href)
                .then(() => setCopied(true))
                .catch(() => setCopied(false));
            }}
          >
            {copied ? "Copied" : "Copy"}
          </button>
        </span>
      )}
    </>
  );
};
