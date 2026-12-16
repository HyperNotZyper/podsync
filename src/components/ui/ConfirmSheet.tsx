import React from "react";
import { Button } from "./Button";
import { Sheet } from "./Sheet";

interface ConfirmSheetProps {
  title: string;
  message: React.ReactNode;
  confirmLabel: string;
  danger?: boolean;
  onConfirm: () => void | Promise<void>;
  onClose: () => void;
}

/** Asks before anything is overwritten, moved, renamed or deleted. */
export function ConfirmSheet({
  title,
  message,
  confirmLabel,
  danger,
  onConfirm,
  onClose,
}: ConfirmSheetProps) {
  const [busy, setBusy] = React.useState(false);
  return (
    <Sheet label={title} onDismiss={busy ? undefined : onClose}>
      {(close) => (
        <div>
          <h2 className="text-[19px] font-medium tracking-tight">{title}</h2>
          <div className="mt-3 text-[13px] leading-6 text-body">{message}</div>
          <div className="mt-6 flex justify-center gap-3">
            <Button.Root size="compact" disabled={busy} onClick={close}>
              Cancel
            </Button.Root>
            <Button.Root
              size="compact"
              intent={danger ? "danger" : "primary"}
              disabled={busy}
              onClick={async () => {
                setBusy(true);
                try {
                  await onConfirm();
                } finally {
                  setBusy(false);
                  close();
                }
              }}
            >
              {confirmLabel}
            </Button.Root>
          </div>
        </div>
      )}
    </Sheet>
  );
}
