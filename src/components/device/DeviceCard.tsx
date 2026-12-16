import { formatBytes, shortPath } from "../../lib/format";
import type { DeviceInfo } from "../../lib/types";
import { IpodIcon } from "../ui/IpodIcon";

export function CapacityBar({ device, className }: { device: DeviceInfo; className?: string }) {
  const used = device.capacity ? ((device.capacity - device.free) / device.capacity) * 100 : 0;
  return (
    <div className={className}>
      <div
        className="capacity-track"
        role="img"
        aria-label={`${Math.round(used)}% of storage used`}
      >
        <div className="capacity-fill" style={{ width: `${used}%` }} />
      </div>
    </div>
  );
}

export function DeviceCard({ device }: { device: DeviceInfo }) {
  return (
    <div className="app-well flex items-center gap-5 px-6 py-5 text-left">
      <IpodIcon size={86} />
      <div className="min-w-0 flex-1">
        <h2 className="truncate text-[22px] font-medium tracking-tight">{device.name}</h2>
        {(device.modelName || device.model) && (
          <p className="text-[12px] text-body">
            {device.modelName ?? `Model ${device.model}`}
            {device.modelName && device.model ? ` (${device.model.replace(/^[a-z]/, "")})` : ""}
            {device.serial ? ` · serial ${device.serial}` : ""}
          </p>
        )}
        <dl className="detail-facts mt-3 border-0 pt-0">
          <dt>Mounted at</dt>
          <dd className="font-mono text-[12px] break-all">{shortPath(device.root)}</dd>
          <dt>File system</dt>
          <dd>
            {device.filesystem}
            {device.readOnly && " (read-only)"}
          </dd>
          <dt>Capacity</dt>
          <dd>{formatBytes(device.capacity)}</dd>
          <dt>Free</dt>
          <dd>{formatBytes(device.free)}</dd>
        </dl>
        <CapacityBar device={device} className="mt-3 max-w-96" />
        <Extensions device={device} />
        {device.warning && (
          <p role="alert" className="mt-3 text-[13px] text-warning">
            {device.warning}
          </p>
        )}
      </div>
    </div>
  );
}

const extensionNames: Record<string, string> = {
  codec: "Codec",
  foldersync: "Folder Sync",
  flac: "FLAC",
  opus: "Opus",
  vorbis: "Vorbis",
  wavpack: "WavPack",
  hireswav: "Hi-Res WAV",
};

/** What the iPod can play: the RepriseOS extensions found on it, and what it says about its codecs. */
function Extensions({ device }: { device: DeviceInfo }) {
  if (!device.reprise && !device.audioCodecs?.length) return null;
  return (
    <div className="mt-3 text-[12px] text-body">
      {device.reprise && (
        <p>
          Extensions on the iPod:{" "}
          {device.extensions?.length
            ? device.extensions.map((e) => extensionNames[e] ?? e).join(", ")
            : "none"}
          .
        </p>
      )}
      {device.audioCodecs && device.audioCodecs.length > 0 && (
        <p>The iPod lists these codecs: {device.audioCodecs.join(", ")}.</p>
      )}
    </div>
  );
}
