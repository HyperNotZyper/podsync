// InstallerScreen from the RepriseOS Installer (GPL-3.0), without its icons.
import type React from "react";
import warningIcon from "../../assets/warning.svg";
import { useHeadingFocus } from "../../hooks/useHeadingFocus";
import { cn } from "../../lib/cn";

const Root: React.FC<React.ComponentProps<"section">> = ({ className, ...props }) => (
  <section className={cn("relative mx-auto w-full text-center", className)} {...props} />
);

function Title({ className, ...props }: React.ComponentPropsWithoutRef<"h1">) {
  const headingRef = useHeadingFocus();
  return (
    <h1
      ref={headingRef}
      tabIndex={-1}
      className={cn(
        "text-[34px] leading-tight font-light tracking-[-0.035em] text-ink outline-none",
        className,
      )}
      {...props}
    />
  );
}

const Description: React.FC<React.ComponentProps<"p">> = ({ className, ...props }) => (
  <p
    className={cn("mx-auto mt-3 max-w-112 text-[15px] leading-6 text-pretty text-body", className)}
    {...props}
  />
);

const Actions: React.FC<React.ComponentProps<"div">> = ({ className, ...props }) => (
  <div
    className={cn("mt-7 flex flex-wrap items-center justify-center gap-3", className)}
    {...props}
  />
);

/** The warning symbol of the installer's beta warning. */
function WarningSymbol({ compact }: { compact?: boolean }) {
  return (
    <img
      src={warningIcon}
      alt=""
      draggable={false}
      className={cn(
        "object-contain drop-shadow-sm select-none",
        compact ? "mt-0.5 size-7 shrink-0" : "mx-auto mb-4 h-16 w-18",
      )}
    />
  );
}

export const Screen = { Root, Title, Description, Actions, Symbol: WarningSymbol };
