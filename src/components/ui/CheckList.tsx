// From the RepriseOS Installer (GPL-3.0), with warning and info states for PodSync.
import { cva } from "class-variance-authority";
import { AnimatePresence, motion, useReducedMotion } from "framer-motion";
import type React from "react";
import { cn } from "../../lib/cn";
import { Spinner } from "./Spinner";

export type CheckStatus = "pending" | "checking" | "ok" | "warning" | "info";

const checkItemVariants = cva("group flex gap-3 px-2 py-3 text-left transition-colors", {
  variants: {
    status: {
      pending: "text-muted",
      checking: "bg-ink/5 text-ink",
      ok: "text-ink",
      warning: "text-ink",
      info: "text-ink",
    },
  },
});

export const CheckStatusIndicator: React.FC<{ status: CheckStatus }> = ({ status }) => {
  const reducedMotion = useReducedMotion();
  return (
    <span
      className="relative mt-0.5 flex size-4 shrink-0 items-center justify-center"
      aria-hidden="true"
    >
      <AnimatePresence mode="wait">
        <motion.span
          key={status}
          className="absolute inset-0 flex items-center justify-center"
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          transition={{ duration: reducedMotion ? 0 : 0.12 }}
        >
          {status === "pending" && <span className="size-3 rounded-full border border-line" />}
          {status === "checking" && <Spinner />}
          {status === "ok" && (
            <svg width="16" height="16" viewBox="0 0 20 20" fill="none" aria-hidden="true">
              <circle cx="10" cy="10" r="9" className="fill-positive" />
              <path
                d="m5.8 10 2.7 2.8 5.7-5.7"
                stroke="white"
                strokeWidth="1.8"
                strokeLinecap="round"
                strokeLinejoin="round"
              />
            </svg>
          )}
          {status === "warning" && (
            <svg width="17" height="16" viewBox="0 0 20 18" fill="none" aria-hidden="true">
              <path d="M10 1.2 19 17H1Z" className="fill-caution" strokeLinejoin="round" />
              <path d="M10 6.5v5" stroke="white" strokeWidth="1.9" strokeLinecap="round" />
              <circle cx="10" cy="14.1" r="1.1" fill="white" />
            </svg>
          )}
          {status === "info" && (
            <svg width="16" height="16" viewBox="0 0 20 20" fill="none" aria-hidden="true">
              <circle cx="10" cy="10" r="9" className="fill-accent" />
              <path d="M10 9v5" stroke="white" strokeWidth="1.9" strokeLinecap="round" />
              <circle cx="10" cy="6" r="1.2" fill="white" />
            </svg>
          )}
        </motion.span>
      </AnimatePresence>
    </span>
  );
};

const CheckListRoot: React.FC<React.ComponentProps<"ul">> = ({ className, ...props }) => (
  <ul className={cn("mx-auto divide-y divide-line border-y border-line", className)} {...props} />
);

interface ICheckListItemProps extends React.ComponentProps<"li"> {
  status: CheckStatus;
}

const CheckListItem: React.FC<ICheckListItemProps> = ({
  status,
  className,
  children,
  ...props
}) => (
  <li className={cn(checkItemVariants({ status }), className)} data-status={status} {...props}>
    <CheckStatusIndicator status={status} />
    {children}
  </li>
);

const CheckListLabel: React.FC<React.ComponentProps<"span">> = ({ className, ...props }) => (
  <span className={cn("text-[13px] leading-5 font-medium", className)} {...props} />
);

const CheckListResult: React.FC<React.ComponentProps<"span">> = ({ className, ...props }) => (
  <span className={cn("text-[12px] leading-5 text-body", className)} {...props} />
);

export const CheckList = {
  Root: CheckListRoot,
  Item: CheckListItem,
  Label: CheckListLabel,
  Result: CheckListResult,
};
