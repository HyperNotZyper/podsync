// Layout of the RepriseOS Installer's ExtensionDetails (GPL-3.0).
import React from "react";
import { defaultCover } from "../../lib/covers";
import { formatBytes, plural } from "../../lib/format";
import type { Album } from "../../lib/types";
import { Button } from "../ui/Button";
import { AlbumChips } from "./AlbumChips";
import { AlbumCover } from "./AlbumCover";
import { CoverPanel } from "./CoverPanel";
import { IssueList } from "./IssueList";
import { SongTable } from "./SongTable";
import { TagEditorSheet } from "./TagEditorSheet";

interface AlbumDetailsProps {
  album: Album;
  side: "source" | "ipod";
  actions: React.ReactNode;
  onMessage: (message: string) => void;
}

export function AlbumDetails({ album, side, actions, onMessage }: AlbumDetailsProps) {
  const titleId = React.useId();
  const [selected, setSelected] = React.useState<Set<string>>(new Set());
  const [editor, setEditor] = React.useState<"edit" | "merge" | null>(null);
  const split = album.issues.some((i) => i.kind === "split");
  const chosen = album.tracks.filter((t) => selected.has(t.path));
  const tracks = chosen.length ? chosen : album.tracks;
  const year = album.tracks.find((t) => t.year)?.year;

  return (
    <article className="flex h-full flex-col text-left" aria-labelledby={titleId}>
      <div className="detail-heading">
        <AlbumCover source={defaultCover(album)} size={72} preview={144} />
        <div className="min-w-0 flex-1">
          <h2
            id={titleId}
            className="flex flex-wrap items-center gap-3 text-[28px] leading-tight font-medium tracking-tight"
          >
            {album.title}
          </h2>
          <p className="mt-1 flex flex-wrap items-center gap-x-2 gap-y-1 text-[13px] text-body">
            <span>
              {album.artist}
              {year ? ` · ${year}` : ""} · {plural(album.tracks.length, "song")} ·{" "}
              {formatBytes(album.size)}
            </span>
            <AlbumChips album={album} side={side} />
          </p>
        </div>
        <div className="flex shrink-0 items-center gap-2">{actions}</div>
      </div>
      <div className="detail-content">
        <CoverPanel album={album} side={side} />
        <div className="min-w-0">
          <IssueList album={album} />
          <div className="mb-3 flex flex-wrap items-center gap-2">
            <Button.Root size="compact" onClick={() => setEditor("edit")}>
              Edit tags{chosen.length ? ` (${chosen.length})` : ""}…
            </Button.Root>
            <Button.Root
              size="compact"
              intent={split ? "primary" : "neutral"}
              onClick={() => setEditor("merge")}
            >
              Merge into one album…
            </Button.Root>
            <span className="text-[12px] text-body">
              {chosen.length ? `${chosen.length} selected` : "Select songs to change only those."}
            </span>
          </div>
          <SongTable
            rows={album.tracks.map((track) => ({ album, track }))}
            showAlbum
            selected={selected}
            onToggle={(path) => {
              const next = new Set(selected);
              if (next.has(path)) next.delete(path);
              else next.add(path);
              setSelected(next);
            }}
            onToggleAll={(paths, on) => setSelected(on ? new Set(paths) : new Set())}
          />
          <dl className="detail-facts">
            <dt>{side === "ipod" ? "Folder" : "Location"}</dt>
            <dd className="font-mono text-[11.5px] break-all">
              {side === "ipod" ? `/Music/${album.folder ?? ""}` : album.dirs.join("\n")}
            </dd>
            {side === "source" && album.ipodFolder !== null && (
              <>
                <dt>On the iPod</dt>
                <dd className="font-mono text-[11.5px] break-all">/Music/{album.ipodFolder}</dd>
              </>
            )}
            <dt>Formats</dt>
            <dd>{album.formats.join(", ")}</dd>
          </dl>
        </div>
      </div>
      {editor && (
        <TagEditorSheet
          mode={editor}
          side={side}
          tracks={tracks}
          onClose={() => setEditor(null)}
          onDone={(message) => {
            setSelected(new Set());
            onMessage(message);
          }}
        />
      )}
    </article>
  );
}
