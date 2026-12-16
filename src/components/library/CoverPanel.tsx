import React from "react";
import { backend, errorText } from "../../lib/backend";
import { defaultCover, embeddedCovers, sameCover, useCoverImage } from "../../lib/covers";
import { appendSessionLog } from "../../lib/sessionLog";
import { scanIpod, setCoverChoice, useApp } from "../../lib/store";
import type { Album, CoverSource } from "../../lib/types";
import { Button } from "../ui/Button";
import { ConfirmSheet } from "../ui/ConfirmSheet";
import { AlbumCover } from "./AlbumCover";

/** The big cover with "Choose other cover…" and the embedded alternatives. */
export function CoverPanel({ album, side }: { album: Album; side: "source" | "ipod" }) {
  const { options } = useApp();
  const chosen = side === "source" ? (options.covers[album.id] ?? null) : null;
  const current = chosen ?? defaultCover(album);
  const url = useCoverImage(current, 320);
  const alternatives = embeddedCovers(album);
  const [pending, setPending] = React.useState<CoverSource | null>(null);
  const [error, setError] = React.useState<string | null>(null);

  async function writeIpodCover(source: CoverSource, replace: boolean) {
    try {
      await backend().invoke("set_ipod_cover", { albumId: album.id, source, replace });
      await scanIpod();
    } catch (e) {
      setError(errorText(e));
    }
  }

  function pick(source: CoverSource) {
    setError(null);
    if (side === "source") {
      setCoverChoice(album.id, source);
      appendSessionLog(
        `Cover for “${album.title}” set to ${source.path}; it is written when you sync.`,
      );
    } else if (album.coverFile) {
      setPending(source);
    } else {
      void writeIpodCover(source, false);
    }
  }

  return (
    <div className="min-w-0">
      <div className="album-cover aspect-square w-full rounded-xl">
        {url ? (
          <img src={url} alt={`Cover of ${album.title}`} className="size-full object-cover" />
        ) : (
          <span className="text-[13px] text-[#c8cbd0]">{current ? "Loading…" : "No cover"}</span>
        )}
      </div>
      <p className="mt-2 text-[12px] text-body">
        {chosen
          ? "Chosen by you; written as cover.jpg when you sync."
          : album.coverFile
            ? `From ${album.coverFile.split("/").pop()}`
            : current
              ? "Embedded in the songs"
              : "No cover found."}
      </p>
      <div className="mt-3 flex flex-wrap gap-2">
        <Button.Root
          size="compact"
          onClick={async () => {
            const path = await backend().pickImage("Choose a cover image");
            if (path) pick({ kind: "file", path });
          }}
        >
          Choose other cover…
        </Button.Root>
        {chosen && (
          <Button.Root size="compact" onClick={() => setCoverChoice(album.id, null)}>
            Use default
          </Button.Root>
        )}
      </div>
      {alternatives.length > 1 && (
        <div className="mt-4">
          <p className="text-[12px] text-warning">
            The songs carry {alternatives.length} different covers. Pick one:
          </p>
          <div className="mt-2 flex flex-wrap gap-2">
            {alternatives.map((alt) => (
              <button
                key={alt.hash}
                type="button"
                title={`${alt.count} songs`}
                aria-pressed={sameCover(alt.source, current)}
                className="cursor-pointer rounded-[9px] p-0.5 outline-none aria-pressed:ring-2 aria-pressed:ring-accent focus-visible:ring-2 focus-visible:ring-focus"
                onClick={() => pick(alt.source)}
              >
                <AlbumCover source={alt.source} size={52} />
              </button>
            ))}
          </div>
        </div>
      )}
      {error && (
        <p role="alert" className="mt-2 text-[12px] text-error">
          {error}
        </p>
      )}
      {pending && (
        <ConfirmSheet
          title="Replace the cover?"
          message={`This folder already has ${album.coverFile?.split("/").pop()}. Replace cover.jpg with the new cover?`}
          confirmLabel="Replace"
          onConfirm={() => writeIpodCover(pending, true)}
          onClose={() => setPending(null)}
        />
      )}
    </div>
  );
}
