// From the RepriseOS Installer (GPL-3.0).
import { AnimatePresence, motion, useReducedMotion } from "framer-motion";
import React from "react";

interface SheetProps {
  label: string;
  onDismiss?: () => void;
  origin?: DOMRect;
  large?: boolean;
  /** A dialog with a fixed header and footer around one scrolling body; the children bring them. */
  fixed?: boolean;
  children: React.ReactNode | ((close: () => void) => React.ReactNode);
}

export function Sheet({ label, onDismiss, origin, large, fixed, children }: SheetProps) {
  const ref = React.useRef<HTMLDialogElement>(null);
  const reduce = useReducedMotion();
  const [open, setOpen] = React.useState(true);

  // Keep the native focus trap in place until the backdrop and panel have both left.
  React.useLayoutEffect(() => {
    const dialog = ref.current;
    if (!dialog) return;
    dialog.showModal();
    if (large) dialog.focus({ preventScroll: true });
    return () => dialog.close();
  }, [large]);

  function dismiss() {
    if (onDismiss) setOpen(false);
  }

  const anchor = origin
    ? {
        x: origin.left + origin.width / 2 - window.innerWidth / 2,
        y: origin.top + origin.height / 2 - window.innerHeight / 2,
      }
    : null;
  const start = anchor
    ? { x: anchor.x * 0.12, y: anchor.y * 0.12, scale: 0.88 }
    : { y: -8, scale: 0.975 };
  const duration = reduce ? 0 : large ? 0.3 : 0.18;

  return (
    <dialog
      ref={ref}
      className={large ? "sheet-layer outline-none" : "sheet-layer"}
      aria-label={label}
      onCancel={(event) => {
        event.preventDefault();
        dismiss();
      }}
    >
      <AnimatePresence onExitComplete={onDismiss}>
        {open && (
          <motion.div
            key="backdrop"
            aria-hidden="true"
            className="sheet-backdrop"
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
            transition={{ duration: reduce ? 0 : 0.18 }}
            onClick={dismiss}
          />
        )}
        {open && (
          <motion.div
            key="panel"
            className={
              large ? "sheet detail-sheet" : fixed ? "sheet dialog-sheet" : "sheet small-sheet"
            }
            initial={{ opacity: 0, ...start }}
            animate={{ opacity: 1, x: 0, y: 0, scale: 1 }}
            transition={{ duration, ease: [0.2, 0.78, 0.22, 1] }}
            exit={{
              opacity: 0,
              scale: 0.965,
              y: 6,
              transition: { duration: reduce ? 0 : 0.16, ease: "easeIn" },
            }}
          >
            {onDismiss && (
              <button type="button" className="sheet-close" aria-label="Close" onClick={dismiss}>
                <svg viewBox="0 0 16 16" aria-hidden="true" width="16" height="16">
                  <path
                    d="M4 4L12 12M4 12L12 4"
                    stroke="currentColor"
                    strokeWidth="1.7"
                    strokeLinecap="round"
                  />
                </svg>
              </button>
            )}
            {typeof children === "function" ? children(dismiss) : children}
          </motion.div>
        )}
      </AnimatePresence>
    </dialog>
  );
}
