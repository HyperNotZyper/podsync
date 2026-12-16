// Layout of the RepriseOS Installer's extension sidebar (GPL-3.0).
import { cn } from "../../lib/cn";
import type { Filters, StatusOption, View } from "../../lib/filters";
import { formatBytes, plural, shortPath } from "../../lib/format";
import { openFolderChoice, refreshAll, useApp } from "../../lib/store";
import { CapacityBar } from "../device/DeviceCard";
import { Button } from "../ui/Button";
import { CheckStatusIndicator } from "../ui/CheckList";
import { IpodIcon } from "../ui/IpodIcon";
import { Select } from "../ui/Select";

const views: [View, string, string][] = [
  ["albums", "Albums", "M4 4h16v16H4z M9 15.5a2 2 0 1 1-.01 0M11 15.5V8l5-1.2"],
  ["artists", "Artists", "M12 12a4 4 0 1 0 0-8 4 4 0 0 0 0 8z M4.5 20a7.5 7.5 0 0 1 15 0"],
  [
    "songs",
    "Songs",
    "M9 18V5l11-2v13 M9 18a3 3 0 1 1-6 0 3 3 0 0 1 6 0z M20 16a3 3 0 1 1-6 0 3 3 0 0 1 6 0z",
  ],
];

interface BrowserSidebarProps {
  filters: Filters;
  statusOptions: StatusOption[];
  busy: boolean;
  change: (patch: Partial<Filters>) => void;
}

export function BrowserSidebar({ filters, statusOptions, busy, change }: BrowserSidebarProps) {
  const { settings, source, device, deviceStatus, ejected, sourceScan, ipodScan } = useApp();
  const scanning = sourceScan.status === "scanning" || ipodScan.status === "scanning";
  return (
    <aside className="flex w-[200px] shrink-0 flex-col overflow-y-auto border-r border-line bg-surface px-[11px] py-5">
      <nav aria-label="Library" className="flex flex-col gap-0.5 select-none">
        <h2 className="sidebar-heading">Library</h2>
        {views.map(([view, name, path]) => (
          <button
            type="button"
            key={view}
            aria-pressed={filters.view === view}
            className={cn(
              "flex cursor-pointer items-center gap-2.5 rounded-md px-3 py-2 text-sm focus-visible:outline-focus",
              view === filters.view ? "bg-ink/10 font-medium text-ink" : "hover:bg-ink/5",
            )}
            onClick={() => change({ view, artist: null })}
          >
            <svg
              width="17"
              height="17"
              fill="none"
              stroke="currentColor"
              strokeWidth="1.9"
              strokeLinejoin="round"
              strokeLinecap="round"
              viewBox="0 0 24 24"
              aria-hidden="true"
            >
              <path d={path} />
            </svg>
            {name}
          </button>
        ))}
      </nav>

      <div className="mt-6">
        <h2 className="sidebar-heading">Source</h2>
        {settings.sourceDirs.length === 0 ? (
          <p className="px-2 text-[12px] leading-4 break-words text-body">
            No music folder chosen.
          </p>
        ) : (
          <ul className="space-y-1 px-2 text-[12px] leading-4 break-words text-body">
            {settings.sourceDirs.map((dir) => (
              <li key={dir} title={dir}>
                {shortPath(dir)}
                {source?.missing?.includes(dir) && (
                  <span className="block text-warning">Not there right now.</span>
                )}
              </li>
            ))}
          </ul>
        )}
        <Button.Root
          size="compact"
          className="mx-2 mt-2 w-[calc(100%-1rem)]"
          disabled={busy}
          onClick={() => void openFolderChoice()}
        >
          {settings.sourceDirs.length > 1
            ? `Folders (${plural(settings.sourceDirs.length, "folder")})…`
            : "Change…"}
        </Button.Root>
      </div>

      <div className="mx-2 mt-5 space-y-3 border-t border-line pt-4 text-xs text-body select-none">
        <Select
          label="Show"
          value={filters.status}
          options={statusOptions}
          onChange={(status) => change({ status })}
        />
        <label className="flex cursor-pointer items-center gap-2">
          <input
            type="checkbox"
            className="app-checkbox"
            checked={filters.issuesOnly}
            onChange={(event) => change({ issuesOnly: event.target.checked })}
          />
          Show issues only
        </label>
      </div>

      <div className="mt-6">
        <h2 className="sidebar-heading">Device</h2>
        <div className="flex items-center gap-2 px-2">
          <IpodIcon size={40} dimmed={!device} />
          <div className="min-w-0 flex-1 text-[12px] leading-4 text-body">
            {device ? (
              <>
                <strong className="block truncate text-[13px] font-medium text-ink">
                  {device.name}
                </strong>
                {(device.modelName ?? device.model) && (
                  <span className="block truncate">{device.modelName ?? device.model}</span>
                )}
                {formatBytes(device.capacity)} · {formatBytes(device.free)} free
                <CapacityBar device={device} className="mt-1.5" />
              </>
            ) : deviceStatus === "looking" ? (
              <span className="flex items-center gap-1">
                <CheckStatusIndicator status="checking" /> Looking…
              </span>
            ) : ejected ? (
              "iPod ejected."
            ) : (
              "Mount your iPod to sync."
            )}
          </div>
        </div>
      </div>

      <div className="mx-2 mt-auto pt-6">
        <Button.Root
          size="compact"
          className="w-full"
          disabled={busy || scanning}
          onClick={() => void refreshAll()}
        >
          Refresh
        </Button.Root>
      </div>
    </aside>
  );
}
