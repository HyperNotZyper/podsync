import React from "react";
import { errorText } from "../../lib/backend";
import { plural } from "../../lib/format";
import { applyTagChange, mergeEdit, type Side, type Target } from "../../lib/tagActions";
import type { TagEdit, TrackInfo } from "../../lib/types";
import { Button } from "../ui/Button";
import { Sheet } from "../ui/Sheet";

interface TagEditorSheetProps {
  mode: "edit" | "merge";
  side: Side;
  tracks: TrackInfo[];
  onClose: () => void;
  onDone: (message: string) => void;
}

/** The value all tracks share, or "" when they differ. */
function common(tracks: TrackInfo[], get: (t: TrackInfo) => string | null): string {
  const values = new Set(tracks.map((t) => get(t) ?? ""));
  return values.size === 1 ? ([...values][0] ?? "") : "";
}

function mostCommon(tracks: TrackInfo[], get: (t: TrackInfo) => string | null): string {
  const counts = new Map<string, number>();
  for (const t of tracks) {
    const v = get(t);
    if (v) counts.set(v, (counts.get(v) ?? 0) + 1);
  }
  return [...counts.entries()].sort((a, b) => b[1] - a[1])[0]?.[0] ?? "";
}

const fields = [
  ["title", "Title"],
  ["artist", "Artist"],
  ["album", "Album"],
  ["albumArtist", "Album artist"],
  ["genre", "Genre"],
  ["year", "Year"],
] as const;
type Field = (typeof fields)[number][0];

export function TagEditorSheet({ mode, side, tracks, onClose, onDone }: TagEditorSheetProps) {
  const initial = React.useMemo(() => {
    const get: Record<Field, (t: TrackInfo) => string | null> = {
      title: (t) => t.title,
      artist: (t) => t.artist,
      album: (t) => t.album,
      albumArtist: (t) => t.albumArtist,
      genre: (t) => t.genre,
      year: (t) => t.year,
    };
    const values = {} as Record<Field, string>;
    for (const [key] of fields)
      values[key] = (mode === "merge" ? mostCommon : common)(tracks, get[key]);
    if (mode === "merge" && !values.albumArtist)
      values.albumArtist = mostCommon(tracks, (t) => t.artist);
    return values;
  }, [mode, tracks]);
  const [values, setValues] = React.useState(initial);
  const [compilation, setCompilation] = React.useState<"keep" | "on" | "off">("keep");
  const [target, setTarget] = React.useState<Target>("ipod");
  const [busy, setBusy] = React.useState(false);
  const [error, setError] = React.useState<string | null>(null);

  const shown = fields.filter(([key]) =>
    mode === "merge"
      ? key === "album" || key === "albumArtist"
      : key !== "title" || tracks.length === 1,
  );

  function edit(): TagEdit {
    if (mode === "merge") return mergeEdit(values.album.trim(), values.albumArtist.trim());
    const out: TagEdit = {};
    for (const [key] of shown) {
      if (values[key] !== initial[key]) out[key] = values[key].trim();
    }
    if (compilation !== "keep") out.compilation = compilation === "on";
    return out;
  }

  const change = edit();
  const empty = Object.keys(change).length === 0 || (mode === "merge" && !values.album.trim());
  const title = mode === "merge" ? "Merge into one album" : "Edit tags";
  const targets: [Target, string][] =
    side === "ipod"
      ? [
          ["ipod", "Only the files on the iPod"],
          ["both", "The iPod and the files in my music folder"],
        ]
      : [
          ["ipod", "Only the copy on the iPod"],
          ["both", "Also my source files"],
        ];

  return (
    <Sheet label={title} onDismiss={busy ? undefined : onClose}>
      {(close) => (
        <form
          className="text-left"
          onSubmit={async (event) => {
            event.preventDefault();
            setBusy(true);
            setError(null);
            try {
              const message = await applyTagChange({
                side,
                paths: tracks.map((t) => t.path),
                edit: change,
                target,
                description: mode === "merge" ? `Merge into “${values.album.trim()}”` : "Edit tags",
              });
              onDone(message);
              close();
            } catch (e) {
              setError(errorText(e));
            } finally {
              setBusy(false);
            }
          }}
        >
          <h2 className="text-center text-[19px] font-medium tracking-tight">{title}</h2>
          <p className="mt-1 text-center text-[13px] text-body">
            {mode === "merge"
              ? `Gives ${plural(tracks.length, "song")} the same ALBUM and ALBUMARTIST and removes COMPILATION, so the iPod shows one album.`
              : `${plural(tracks.length, "song")}. Fields left as they are stay unchanged.`}
          </p>
          <div className="mt-5 grid gap-3">
            {shown.map(([key, label]) => (
              <label key={key} className="field">
                {label}
                <input
                  value={values[key]}
                  placeholder={mode === "edit" && tracks.length > 1 && !initial[key] ? "Mixed" : ""}
                  onChange={(e) => setValues({ ...values, [key]: e.target.value })}
                />
              </label>
            ))}
            {mode === "edit" && (
              <label className="field">
                Compilation
                <select
                  value={compilation}
                  onChange={(e) => setCompilation(e.target.value as typeof compilation)}
                >
                  <option value="keep">Leave as it is</option>
                  <option value="on">Set COMPILATION</option>
                  <option value="off">Remove COMPILATION</option>
                </select>
              </label>
            )}
          </div>
          <fieldset className="mt-5 space-y-1.5 border-t border-line pt-4 text-[13px]">
            <legend className="mb-1.5 text-[12px] text-body">Change</legend>
            {targets.map(([value, label]) => (
              <label key={value} className="flex cursor-pointer items-center gap-2">
                <input
                  type="radio"
                  name="target"
                  checked={target === value}
                  onChange={() => setTarget(value)}
                />
                {label}
              </label>
            ))}
          </fieldset>
          <p className="mt-3 text-[12px] text-body">
            The original tags are saved first, so you can undo this.
          </p>
          {error && (
            <p role="alert" className="mt-3 text-[13px] text-error">
              {error}
            </p>
          )}
          <div className="mt-6 flex justify-center gap-3">
            <Button.Root size="compact" type="button" disabled={busy} onClick={close}>
              Cancel
            </Button.Root>
            <Button.Root size="compact" intent="primary" type="submit" disabled={busy || empty}>
              {busy ? "Saving…" : mode === "merge" ? "Merge" : "Save"}
            </Button.Root>
          </div>
        </form>
      )}
    </Sheet>
  );
}
