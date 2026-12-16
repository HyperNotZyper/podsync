import type React from "react";
import { backend, backendAvailable } from "../../lib/backend";
import { cn } from "../../lib/cn";
import { appendSessionLog } from "../../lib/sessionLog";

interface IExternalLinkProps extends Omit<React.ComponentProps<"a">, "href"> {
  href: string;
}

/** Opens in the system browser instead of the app window. */
export const ExternalLink: React.FC<IExternalLinkProps> = ({ href, className, ...props }) => (
  <a
    href={href}
    target="_blank"
    rel="noopener noreferrer"
    className={cn(
      "rounded-sm underline decoration-current/50 underline-offset-4 outline-none hover:text-ink focus-visible:ring-2 focus-visible:ring-focus/50",
      className,
    )}
    onClick={(event) => {
      event.stopPropagation();
      if (!backendAvailable()) return;
      event.preventDefault();
      backend()
        .openUrl(href)
        .catch((error: unknown) => appendSessionLog(`Could not open ${href}: ${String(error)}`));
    }}
    {...props}
  />
);
