// Rows as the RepriseOS Installer's ExtensionRow (GPL-3.0).
import type React from "react";
import { defaultCover } from "../../lib/covers";
import { formatBytes, plural } from "../../lib/format";
import type { Album, CoverSource } from "../../lib/types";
import { AlbumChips } from "./AlbumChips";
import { AlbumCover } from "./AlbumCover";

interface AlbumRowProps {
  album: Album;
  side: "source" | "ipod";
  cover?: CoverSource | null;
  action: React.ReactNode;
  onOpen: (origin: DOMRect) => void;
}

export function AlbumRow({ album, side, cover, action, onOpen }: AlbumRowProps) {
  return (
    <li className="border-t border-line first:border-t-0">
      <div className="catalog-row border-0">
        <AlbumCover source={cover ?? defaultCover(album)} />
        <div className="min-w-0 flex-1">
          <p className="flex flex-wrap items-center gap-x-2 gap-y-1">
            <button
              type="button"
              className="catalog-title"
              onClick={({ currentTarget }) =>
                onOpen((currentTarget.closest("li") ?? currentTarget).getBoundingClientRect())
              }
            >
              {album.title}
            </button>
            <AlbumChips album={album} side={side} />
          </p>
          <p className="mt-0.5 truncate text-[12px] leading-5 text-body">
            {album.artist} · {plural(album.tracks.length, "song")} · {formatBytes(album.size)}
            {side === "ipod" && album.folder !== null && (
              <span className="text-muted"> · /Music/{album.folder}</span>
            )}
          </p>
        </div>
        <div className="relative z-10 flex shrink-0 items-center gap-3">{action}</div>
      </div>
    </li>
  );
}
