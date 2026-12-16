import { formatBytes } from "../../lib/format";
import { closeDeviceChoice, selectDevice, useApp } from "../../lib/store";
import { IpodIcon } from "../ui/IpodIcon";
import { Sheet } from "../ui/Sheet";

/** Several iPods are connected and none was used last: choose which one to use. */
export function ChooseIpodSheet() {
  const { devices } = useApp();
  return (
    <Sheet label="Choose an iPod" onDismiss={closeDeviceChoice}>
      {(close) => (
        <div className="w-[30rem] max-w-full text-left">
          <h2 className="text-center text-[19px] font-medium tracking-tight">Which iPod?</h2>
          <p className="mt-1 text-center text-[13px] text-body">
            More than one iPod is connected. PodSync remembers your choice.
          </p>
          <ul className="mt-4 space-y-2">
            {devices.map((d) => (
              <li key={d.id ?? d.root}>
                <button
                  type="button"
                  className="app-well flex w-full cursor-pointer items-center gap-4 px-4 py-3 text-left hover:bg-ink/5"
                  onClick={() => {
                    close();
                    void selectDevice(d);
                  }}
                >
                  <IpodIcon size={44} />
                  <span className="min-w-0 flex-1">
                    <strong className="block truncate text-[14px] font-medium">{d.name}</strong>
                    <span className="block text-[12px] text-body">
                      {d.modelName ?? d.model ?? "iPod"} · {formatBytes(d.capacity)} ·{" "}
                      {formatBytes(d.free)} free
                    </span>
                  </span>
                </button>
              </li>
            ))}
          </ul>
        </div>
      )}
    </Sheet>
  );
}
