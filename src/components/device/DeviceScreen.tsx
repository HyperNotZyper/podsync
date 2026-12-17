import { useHeadingFocus } from "../../hooks/useHeadingFocus";
import { useUdisks } from "../../hooks/useUdisks";
import {
  chooseIpodFolder,
  scanIpod,
  selectDevice,
  setAutoOptions,
  setConvertSettings,
  useApp,
} from "../../lib/store";
import { Button } from "../ui/Button";
import { HomeButton } from "../ui/HomeButton";
import { IpodIcon } from "../ui/IpodIcon";
import { DeviceCard } from "./DeviceCard";
import { DeviceChecks } from "./DeviceChecks";
import { EjectPanel } from "./EjectPanel";
import { ExtensionsPanel } from "./ExtensionsPanel";
import { FolderSyncPanel } from "./FolderSyncPanel";
import { MountPanel } from "./MountPanel";

interface DeviceScreenProps {
  onBack: () => void;
  onOpenLibraryIssues: () => void;
  onOpenCoverCheck: () => void;
}

export function DeviceScreen({ onBack, onOpenLibraryIssues, onOpenCoverCheck }: DeviceScreenProps) {
  const { device, devices, deviceStatus, deviceError, ipodScan, settings } = useApp();
  const headingRef = useHeadingFocus();
  const [udisks] = useUdisks(false);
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
          <h2 className="sidebar-heading mt-7 mb-2">RepriseOS extensions</h2>
          <ExtensionsPanel />
          <h2 className="sidebar-heading mt-7 mb-1">Health checks</h2>
          <DeviceChecks
            onOpenLibraryIssues={onOpenLibraryIssues}
            onOpenCoverCheck={onOpenCoverCheck}
          />
          <h2 className="sidebar-heading mt-7 mb-2">Last Folder Sync run</h2>
          <FolderSyncPanel />
          <h2 className="sidebar-heading mt-7 mb-2">When an iPod is plugged in</h2>
          <div className="space-y-2 px-2 text-[13px]">
            <p className="text-body">
              PodSync always shows how many new albums are ready. It writes nothing until you press
              Sync, unless you choose otherwise here.
            </p>
            {udisks?.supported && (
              <label className="flex cursor-pointer items-center gap-2">
                <input
                  type="checkbox"
                  className="app-checkbox"
                  checked={settings.autoMount ?? true}
                  onChange={(e) => void setAutoOptions({ autoMount: e.target.checked })}
                />
                Mount my iPod automatically
              </label>
            )}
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
          <h2 className="sidebar-heading mt-7 mb-2">Songs the iPod cannot play</h2>
          <div className="space-y-2 px-2 text-[13px]">
            <p className="text-body">
              The iPod skips songs above 96 kHz and songs with more than two channels. Before such
              songs are synced, PodSync asks what to do. Converting only changes the copy on the
              iPod; your music folder is never touched.
            </p>
            <fieldset className="space-y-1 border-0 p-0">
              <legend className="sr-only">When songs the iPod cannot play are synced</legend>
              {(
                [
                  [null, "Ask me every time"],
                  ["convert", "Always convert (downsample)"],
                  ["skip", "Always skip these songs"],
                ] as const
              ).map(([value, label]) => (
                <label key={label} className="flex cursor-pointer items-center gap-2">
                  <input
                    type="radio"
                    name="convert-choice"
                    className="app-checkbox"
                    checked={(settings.convertChoice ?? null) === value}
                    onChange={() => void setConvertSettings({ convertChoice: value })}
                  />
                  {label}
                </label>
              ))}
            </fieldset>
            <label className="flex cursor-pointer items-center gap-2">
              <input
                type="checkbox"
                className="app-checkbox"
                checked={settings.saveBattery ?? false}
                onChange={(e) => void setConvertSettings({ saveBattery: e.target.checked })}
              />
              Save battery: also convert songs above 16-bit or 48 kHz to 16-bit
            </label>
            <p className="pl-6 text-[12px] text-muted">
              The iPod plays these songs but converts them while playing, which uses more battery.
            </p>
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
          <MountPanel />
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
