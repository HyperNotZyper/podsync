import React from "react";

/** A small iPod classic, drawn for PodSync. */
export function IpodIcon({ size = 44, dimmed = false }: { size?: number; dimmed?: boolean }) {
  const id = React.useId();
  return (
    <svg
      width={size * 0.62}
      height={size}
      viewBox="0 0 62 100"
      aria-hidden="true"
      className="shrink-0 drop-shadow-sm"
      opacity={dimmed ? 0.45 : 1}
    >
      <defs>
        <linearGradient id={`${id}b`} x1="0" y1="0" x2="1" y2="1">
          <stop offset="0" stopColor="#fdfdfe" />
          <stop offset=".5" stopColor="#d5dae1" />
          <stop offset="1" stopColor="#eef1f4" />
        </linearGradient>
        <linearGradient id={`${id}s`} x2="0" y2="1">
          <stop offset="0" stopColor="#5ab4ff" />
          <stop offset="1" stopColor="#1a5fd0" />
        </linearGradient>
      </defs>
      <rect x="1" y="1" width="60" height="98" rx="9" fill={`url(#${id}b)`} stroke="#8e98a5" />
      <rect x="7" y="7" width="48" height="36" rx="2.5" fill="#1f2632" />
      <rect x="9" y="9" width="44" height="32" rx="1.5" fill={`url(#${id}s)`} />
      <circle cx="31" cy="71" r="19" fill="#f4f6f8" stroke="#aab2bd" />
      <circle cx="31" cy="71" r="7" fill="#e2e6eb" stroke="#aab2bd" />
    </svg>
  );
}
