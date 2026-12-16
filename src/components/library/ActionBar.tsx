import React from "react";
import { errorText } from "../../lib/backend";
import { useApp } from "../../lib/store";
import { undoLastChange } from "../../lib/tagActions";
import { Button } from "../ui/Button";

interface ActionBarProps {
  message: string | null;
  onMessage: (message: string) => void;
  children?: React.ReactNode;
  summary?: React.ReactNode;
}

/** The bar under the list: what is selected, the last change with Undo, and the main action. */
export function ActionBar({ message, onMessage, children, summary }: ActionBarProps) {
  const { lastBackup } = useApp();
  const [busy, setBusy] = React.useState(false);
  return (
    <div className="action-bar">
      <div className="min-w-0 flex-1 truncate text-body" role="status">
        {message ?? summary}
      </div>
      {lastBackup && !lastBackup.undone && (
        <Button.Root
          size="compact"
          disabled={busy}
          title={`Undo “${lastBackup.description}”`}
          onClick={async () => {
            setBusy(true);
            try {
              onMessage(await undoLastChange());
            } catch (e) {
              onMessage(errorText(e));
            } finally {
              setBusy(false);
            }
          }}
        >
          Undo
        </Button.Root>
      )}
      {children}
    </div>
  );
}
