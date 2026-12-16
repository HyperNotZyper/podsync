import { plural } from "../lib/format";
import { dismissNotice, syncFromNotice, useApp } from "../lib/store";
import { Button } from "./ui/Button";

/** Messages above the footer: new albums for the iPod that just appeared, or a mount problem. */
export function Notices() {
  const { insertNotice, mountError } = useApp();
  if (!insertNotice && !mountError) return null;
  return (
    <div className="pointer-events-none absolute inset-x-0 bottom-14 z-20 flex justify-center px-6">
      <div
        aria-live="polite"
        className="app-well pointer-events-auto flex max-w-[44rem] items-center gap-4 px-5 py-3 text-left shadow-lg"
      >
        {insertNotice ? (
          <>
            <p className="text-[13px]">
              {insertNotice.albumIds.length > 0 ? (
                <>
                  <strong className="font-medium">{insertNotice.deviceName}</strong> is connected:{" "}
                  {plural(insertNotice.albumIds.length, "new album")} ready to sync.
                </>
              ) : (
                <>
                  <strong className="font-medium">{insertNotice.deviceName}</strong> is connected.
                </>
              )}
              {insertNotice.withWarnings > 0 &&
                ` ${plural(insertNotice.withWarnings, "other new album")} ${insertNotice.withWarnings === 1 ? "has" : "have"} warnings; look at them in Sync Music.`}
            </p>
            {insertNotice.albumIds.length > 0 && (
              <Button.Root size="compact" intent="primary" onClick={syncFromNotice}>
                Sync
              </Button.Root>
            )}
          </>
        ) : (
          <p role="alert" className="text-[13px] text-warning">
            {mountError}
          </p>
        )}
        <Button.Root size="compact" onClick={dismissNotice}>
          Dismiss
        </Button.Root>
      </div>
    </div>
  );
}
