import { useHeadingFocus } from "../../hooks/useHeadingFocus";
import { chooseIpodFolder, scanIpod, selectDevice, setAutoOptions, useApp } from "../../lib/store";
import { Button } from "../ui/Button";
import { HomeButton } from "../ui/HomeButton";
import { IpodIcon } from "../ui/IpodIcon";
import { DeviceCard } from "./DeviceCard";
import { DeviceChecks } from "./DeviceChecks";
import { EjectPanel } from "./EjectPanel";

interface DeviceScreenProps {
  onBack: () => void;
  onOpenLibraryIssues: () => void;
}

export function DeviceScreen({ onBack, onOpenLibraryIssues }: DeviceScreenProps) {
  const { device, devices, deviceStatus, deviceError, ipodScan, settings } = useApp();
  const headingRef = useHeadingFocus();
  return (
    <section aria-labelledby="device-title" className="text-left">
      <div className="mb-6 grid grid-cols-[1fr_auto_1fr] items-center">
        <HomeButton onClick={onBack} />
        <h1
          id="device-title"
          ref={headingRef}
          tabIndex={-1}
          className="text-[28px] font-light tracking-[-0.03em] outline-none"
        >
          Device
        </h1>
        <div className="flex justify-end gap-2">
          {device && (
            <Button.Root
              size="compact"
              disabled={ipodScan.status === "scanning"}
              onClick={() => void scanIpod()}
            >
              Check again
            </Button.Root>
          )}
          <Button.Root size="compact" onClick={() => void chooseIpodFolder()}>
            Choose iPod…
          </Button.Root>
        </div>
      </div>

      {device ? (
        <>
          {devices.length > 1 && (
            <fieldset className="mb-3 flex flex-wrap gap-2 border-0 p-0">
              <legend className="sr-only">Connected iPods</legend>
              {devices.map((d) => (
                <Button.Root
                  key={d.id ?? d.root}
                  size="compact"
                  intent={d.root === device.root ? "primary" : "neutral"}
                  aria-pressed={d.root === device.root}
                  onClick={() => void selectDevice(d)}
                >
                  {d.name}
                </Button.Root>
              ))}
            </fieldset>
          )}
          <DeviceCard device={device} />
          <h2 className="sidebar-heading mt-7 mb-1">Health checks</h2>
          <DeviceChecks onOpenLibraryIssues={onOpenLibraryIssues} />
          <h2 className="sidebar-heading mt-7 mb-2">When an iPod is plugged in</h2>
          <div className="space-y-2 px-2 text-[13px]">
            <p className="text-body">
              PodSync always shows how many new albums are ready. It writes nothing until you press
              Sync, unless you choose otherwise here.
            </p>
            <label className="flex cursor-pointer items-center gap-2">
              <input
                type="checkbox"
                className="app-checkbox"
                checked={settings.autoSync}
                onChange={(e) => void setAutoOptions({ autoSync: e.target.checked })}
              />
              Sync new albums automatically
            </label>
            <label
              className={`flex items-center gap-2 pl-6 ${settings.autoSync ? "cursor-pointer" : "opacity-50"}`}
            >
              <input
                type="checkbox"
                className="app-checkbox"
                disabled={!settings.autoSync}
                checked={settings.autoEject}
                onChange={(e) => void setAutoOptions({ autoEject: e.target.checked })}
              />
              Then eject the iPod safely
            </label>
          </div>
          <div className="mt-8 border-t border-line pt-6">
            <EjectPanel />
          </div>
        </>
      ) : (
        <div className="app-well flex flex-col items-center gap-3 px-6 py-12 text-center">
          <IpodIcon size={86} dimmed />
          <p className="text-[17px] font-medium">
            {deviceStatus === "looking" ? "Looking for your iPod…" : "Mount your iPod to sync."}
          </p>
          <p className="max-w-112 text-[13px] text-body">
            Connect the iPod and open it in Dolphin, or choose its folder by hand. PodSync notices
            it as soon as it is mounted.
          </p>
          <EjectPanel />
          {deviceError && (
            <p role="alert" className="text-[13px] text-error">
              {deviceError}
            </p>
          )}
        </div>
      )}
    </section>
  );
}
