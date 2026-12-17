import { formatBytes, shortPath } from "../../lib/format";
import type { DeviceInfo } from "../../lib/types";
import { IpodIcon } from "../ui/IpodIcon";
import { EjectButton } from "./EjectButton";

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
        <div className="flex flex-wrap items-start justify-between gap-x-4 gap-y-2">
          <div className="min-w-0 flex-1 basis-56">
            <h2 className="text-[22px] font-medium tracking-tight break-words">{device.name}</h2>
            {(device.modelName || device.model) && (
              <p className="text-[12px] text-body">
                {device.modelName ?? `Model ${device.model}`}
                {device.modelName && device.model ? ` (${device.model.replace(/^[a-z]/, "")})` : ""}
                {device.serial ? ` · serial ${device.serial}` : ""}
              </p>
            )}
          </div>
          <EjectButton />
        </div>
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

/** What the iPod lists about its codecs. The RepriseOS extensions are not listed here: the
 * "RepriseOS extensions" check says whether the ones your music needs are installed. */
function Extensions({ device }: { device: DeviceInfo }) {
  if (!device.audioCodecs?.length) return null;
  return (
    <div className="mt-3 text-[12px] text-body">
      <p>The iPod lists these codecs: {device.audioCodecs.join(", ")}.</p>
    </div>
  );
}
