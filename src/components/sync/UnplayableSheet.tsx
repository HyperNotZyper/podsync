import React from "react";
import { plural } from "../../lib/format";
import type { AffectedSong, SyncPlan, UnplayableChoice } from "../../lib/types";
import { Button } from "../ui/Button";
import { Screen } from "../ui/Screen";

interface UnplayableSheetProps {
  plan: SyncPlan;
  /** Called with the choice and whether to remember it. */
  onChoose: (choice: UnplayableChoice, remember: boolean) => void;
  onCancel: () => void;
}

/** How many songs are listed before the list folds away. */
const FOLD_AFTER = 5;

/**
 * Shown before a sync that includes songs the iPod cannot play: the beta warning's layout (symbol,
 * title, description, framed text, actions) with the songs, what the iPod does with them, and the
 * choice. Nothing has been written when this is on screen.
 */
export function UnplayableSheet({ plan, onChoose, onCancel }: UnplayableSheetProps) {
  const [remember, setRemember] = React.useState(false);
  const affected = plan.affected ?? [];
  const convertible = affected.filter((a) => a.convertible);
  const stuck = affected.filter((a) => !a.convertible);
  const downmix = convertible.some((a) => a.conversion?.includes("channels → stereo"));
  const flacMissing = (plan.missingExtensions ?? []).some((m) => m.id === "flac");
  const folded = affected.length > FOLD_AFTER;

  return (
    <Screen.Root aria-labelledby="unplayable-title" className="w-[34rem] max-w-full">
      <Screen.Symbol />
      <h2
        id="unplayable-title"
        className="text-[22px] leading-tight font-light tracking-[-0.03em] text-ink"
      >
        {plural(affected.length, "song")} will not play on your iPod
      </h2>
      <Screen.Description className="text-[13.5px]">
        The iPod skips songs above 96 kHz and songs with more than two channels, so they would be on
        the iPod without ever playing.{" "}
        <strong className="font-bold text-ink">Nothing has been written yet.</strong>
      </Screen.Description>

      <div className="mx-auto mt-4 max-w-120 border-y border-line px-2 py-3 text-left">
        {folded ? (
          <details>
            <summary className="cursor-pointer text-[13px] font-semibold text-ink select-none">
              Show the {affected.length} songs
            </summary>
            <SongList songs={affected} />
          </details>
        ) : (
          <SongList songs={affected} />
        )}
      </div>

      <div className="mx-auto mt-3 max-w-120 space-y-2 text-left text-[12.5px] leading-5 text-body">
        {convertible.length > 0 && (
          <p>
            <strong className="font-semibold text-ink">Convert (downsample)</strong> puts a FLAC
            copy on the iPod that it can play. The sample rate comes down to 96 or 88.2 kHz
            {downmix ? ", and songs with more than two channels are mixed down to stereo" : ""}.
            Tags and cover stay. The original in your music folder is not touched.
          </p>
        )}
        {stuck.length > 0 && (
          <p>
            PodSync cannot convert {plural(stuck.length, "song")} (
            {[...new Set(stuck.map((s) => s.quality.split(" · ")[0]))].join(", ")}) without another
            program, so {stuck.length === 1 ? "it is" : "they are"} always skipped.
          </p>
        )}
        {flacMissing && convertible.length > 0 && (
          <p role="alert" className="text-warning">
            The FLAC extension is not installed on the iPod: converted songs stay at 0:00 until you
            install it with the RepriseOS Installer.
          </p>
        )}
      </div>

      <label className="mx-auto mt-4 flex w-fit cursor-pointer items-center gap-2 text-[13px]">
        <input
          type="checkbox"
          className="app-checkbox"
          checked={remember}
          onChange={(e) => setRemember(e.target.checked)}
        />
        Remember my choice
      </label>
      <p className="mt-1 text-[11.5px] text-muted">You can change it later on the Device screen.</p>

      <Screen.Actions className="mt-5">
        <Button.Root size="compact" onClick={onCancel}>
          Cancel
        </Button.Root>
        <Button.Root size="compact" onClick={() => onChoose("skip", remember)}>
          Skip these songs
        </Button.Root>
        {convertible.length > 0 && (
          <Button.Root
            size="compact"
            intent="primary"
            onClick={() => onChoose("convert", remember)}
          >
            Convert (downsample)
          </Button.Root>
        )}
      </Screen.Actions>
    </Screen.Root>
  );
}

function SongList({ songs }: { songs: AffectedSong[] }) {
  const albums = [...new Set(songs.map((s) => s.albumId))];
  return (
    <div className="mt-2 max-h-52 space-y-2 overflow-auto text-[12.5px]">
      {albums.map((id) => {
        const inAlbum = songs.filter((s) => s.albumId === id);
        return (
          <section key={id}>
            <h3 className="font-semibold text-ink">
              {inAlbum[0]?.album}{" "}
              <span className="font-normal text-body">· {inAlbum[0]?.artist}</span>
            </h3>
            <ul className="mt-0.5 space-y-0.5">
              {inAlbum.map((song) => (
                <li key={song.source}>
                  <span className="font-mono text-[11.5px]">{song.fileName}</span>{" "}
                  <span className="text-body">
                    {song.conversion ? song.conversion.replace(/^converted: /, "") : song.quality}
                  </span>
                  <span className="block text-[11.5px] text-warning">{song.reasons[0]}</span>
                </li>
              ))}
            </ul>
          </section>
        );
      })}
    </div>
  );
}
