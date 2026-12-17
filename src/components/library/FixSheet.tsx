import React from "react";
import { backend, errorText } from "../../lib/backend";
import { plural } from "../../lib/format";
import { addPendingEdits, recordBackup, runTask, scanIpod } from "../../lib/store";
import { subjectLabel, subjectOf } from "../../lib/subject";
import { undoLastChange } from "../../lib/tagActions";
import type { Album, FixOption, FixPlan, FixProblem, FixReport } from "../../lib/types";
import { Button } from "../ui/Button";
import { Screen } from "../ui/Screen";
import { Sheet } from "../ui/Sheet";

type Stage =
  | { kind: "planning" }
  | { kind: "review"; plan: FixPlan }
  | { kind: "confirm"; plan: FixPlan }
  | { kind: "done"; plan: FixPlan; report: FixReport; undone: boolean }
  | { kind: "error"; message: string };

/** The option chosen for each problem; a problem that is not in the map is left alone. */
type Picks = Record<string, string>;

const FOLD_AFTER = 4;

interface FixSheetProps {
  /** The album to fix: on the iPod (`side` "ipod") or a new one in the music folder. */
  album: Album;
  side: "ipod" | "source";
  onClose: () => void;
  onDone: (message: string) => void;
  /** Opens the tag editor for the songs of this album; offered when a problem is about tags. */
  onEditTags?: (album: Album) => void;
}

/** Problems that are about tags, which PodSync cannot fill in itself but Edit tags can. */
const TAG_PROBLEMS = ["other-NoAlbum", "track-numbers"];

/**
 * Fix: what is wrong with an album, in plain words, and what each fix would change. Nothing is
 * written before "Fix selected". The result has Undo for the tag changes, and the library is read
 * again afterwards, so a solved album leaves the Issues list.
 */
export function FixSheet({ album, side, onClose, onDone, onEditTags }: FixSheetProps) {
  const [stage, setStage] = React.useState<Stage>({ kind: "planning" });
  const [picks, setPicks] = React.useState<Picks>({});

  React.useEffect(() => {
    let cancelled = false;
    backend()
      .invoke<FixPlan>("plan_album_fixes", { albumId: album.id, side })
      .then((plan) => {
        if (cancelled) return;
        const start: Picks = {};
        for (const p of plan.problems) if (p.defaultOption) start[p.id] = p.defaultOption;
        setPicks(start);
        setStage({ kind: "review", plan });
      })
      .catch((e: unknown) => !cancelled && setStage({ kind: "error", message: errorText(e) }));
    return () => {
      cancelled = true;
    };
  }, [album.id, side]);

  const chosen = (plan: FixPlan) =>
    plan.problems.flatMap((p) => {
      const option = p.options.find((o) => o.id === picks[p.id]);
      return option ? [{ problem: p, option }] : [];
    });

  /** What the chosen fixes are about: the song when they touch one, the album otherwise. */
  const subject = (list: { option: FixOption }[]) => {
    const files = new Set(list.flatMap(({ option }) => option.files ?? []));
    const items = album.tracks
      .filter((t) => files.has(t.path))
      .map((t) => subjectOf(t, album.title));
    return subjectLabel(items) || album.title;
  };

  async function run(plan: FixPlan) {
    const list = chosen(plan);
    if (side === "source") {
      // A new album: the tag fixes are kept and written to the copies when you sync.
      const files = new Set<string>();
      for (const { option } of list) {
        for (const { path, edit } of option.edits) {
          addPendingEdits([path], edit);
          files.add(path);
        }
      }
      const report: FixReport = {
        problemsFixed: list.length,
        filesChanged: files.size,
        converted: 0,
        removed: 0,
        covers: 0,
        backup: null,
        cancelled: false,
        done: [
          `Kept the changes for ${plural(files.size, "song")}; they are written to the copies on the iPod when you sync`,
        ],
        notDone: [],
        errors: [],
      };
      setStage({ kind: "done", plan, report, undone: false });
      return;
    }
    try {
      const report = await runTask(`Fixing “${subject(list)}”`, (channel) =>
        backend().invoke<FixReport>("apply_album_fixes", {
          albumId: album.id,
          choices: list.map(({ problem, option }) => ({ problem: problem.id, option: option.id })),
          onProgress: channel,
        }),
      );
      recordBackup(report.backup);
      setStage({ kind: "done", plan, report, undone: false });
      onDone(summaryLine(report));
    } catch (e) {
      setStage({ kind: "error", message: errorText(e) });
    } finally {
      await scanIpod();
    }
  }

  const label = `Fix “${album.title}”`;
  const where = album.folder ? ` · /Music/${album.folder}` : "";
  return (
    <Sheet label={label} onDismiss={onClose} fixed>
      {(close) => (
        <div className="flex min-h-0 flex-1 flex-col text-left">
          {stage.kind === "planning" && (
            <p role="status" className="px-8 py-10 text-center text-[13px] text-body">
              Looking at “{album.title}”…
            </p>
          )}
          {stage.kind === "error" && (
            <Screen.Root aria-label="Fix failed" className="px-8 py-8">
              <h2 className="text-[19px] font-medium">Fix did not work</h2>
              <p role="alert" className="mt-3 text-[13px] text-error">
                {stage.message}
              </p>
              <Screen.Actions>
                <Button.Root size="compact" onClick={close}>
                  Close
                </Button.Root>
              </Screen.Actions>
            </Screen.Root>
          )}
          {stage.kind === "review" && (
            <Review
              plan={stage.plan}
              picks={picks}
              setPicks={setPicks}
              where={where}
              onCancel={close}
              onEditTags={
                onEditTags &&
                stage.plan.problems.some(
                  (p) => TAG_PROBLEMS.includes(p.id) && p.options.length === 0,
                )
                  ? () => {
                      close();
                      onEditTags(album);
                    }
                  : undefined
              }
              onFix={() =>
                chosen(stage.plan).some(({ option }) => option.id === "remove")
                  ? setStage({ kind: "confirm", plan: stage.plan })
                  : void run(stage.plan)
              }
            />
          )}
          {stage.kind === "confirm" && (
            <Screen.Root aria-labelledby="fix-confirm" className="px-8 py-8">
              <Screen.Symbol />
              <h2 id="fix-confirm" className="text-[22px] font-light tracking-[-0.03em] text-ink">
                Remove songs from the iPod?
              </h2>
              <Screen.Description className="text-[13.5px]">
                {chosen(stage.plan)
                  .filter(({ option }) => option.id === "remove")
                  .flatMap(({ option }) => option.preview)
                  .join("; ")}
                . This deletes the files from the iPod. Your music folder is not touched.
              </Screen.Description>
              <Screen.Actions>
                <Button.Root
                  size="compact"
                  onClick={() => setStage({ kind: "review", plan: stage.plan })}
                >
                  Back
                </Button.Root>
                <Button.Root size="compact" intent="danger" onClick={() => void run(stage.plan)}>
                  Remove and fix
                </Button.Root>
              </Screen.Actions>
            </Screen.Root>
          )}
          {stage.kind === "done" && (
            <Done
              report={stage.report}
              undone={stage.undone}
              source={side === "source"}
              onUndo={async () => {
                try {
                  const text = await undoLastChange();
                  setStage({ ...stage, undone: true });
                  onDone(text);
                } catch (e) {
                  onDone(errorText(e));
                }
              }}
              onClose={close}
            />
          )}
        </div>
      )}
    </Sheet>
  );
}

export function summaryLine(report: FixReport): string {
  const of = report.subject ? ` of “${report.subject}”` : "";
  const head = report.cancelled
    ? "Stopped"
    : `Fixed ${plural(report.problemsFixed, "problem")}${of}`;
  return `${head}, changed ${plural(report.filesChanged, "file")}${report.removed ? `, removed ${plural(report.removed, "song")}` : ""}.`;
}

function Review({
  plan,
  picks,
  setPicks,
  where,
  onCancel,
  onEditTags,
  onFix,
}: {
  plan: FixPlan;
  picks: Picks;
  setPicks: (picks: Picks) => void;
  /** " · /Music/Cover 440", so albums with the same or no name can be told apart. */
  where: string;
  onCancel: () => void;
  onEditTags?: () => void;
  onFix: () => void;
}) {
  const fixable = plan.problems.filter((p) => p.options.length > 0);
  const count = fixable.filter((p) => picks[p.id]).length;
  return (
    <>
      <header className="shrink-0 px-8 pt-7 pr-16 pb-3">
        <h2
          id="fix-title"
          className="text-[22px] leading-tight font-light tracking-[-0.03em] text-ink"
        >
          {plan.problems.length === 0
            ? "Nothing to fix"
            : `${plural(plan.problems.length, "problem")} with “${plan.title}”`}
          {where && <span className="text-[14px] text-muted">{where}</span>}
        </h2>
        <p className="mt-1 text-[12.5px] text-body">
          {plan.side === "source"
            ? "Nothing is written to your music folder. Tag fixes are kept and written to the copies on the iPod when you sync."
            : "Only the copies on the iPod change. Your music folder is not touched. Nothing is written before you press Fix selected."}
        </p>
      </header>
      <ul
        aria-labelledby="fix-title"
        className="min-h-0 flex-1 space-y-3 overflow-y-auto border-y border-line px-8 py-3"
      >
        {plan.problems.map((p) => (
          <ProblemCard
            key={p.id}
            problem={p}
            pick={picks[p.id]}
            onPick={(id) => {
              const next = { ...picks };
              if (id) next[p.id] = id;
              else delete next[p.id];
              setPicks(next);
            }}
          />
        ))}
      </ul>
      <footer className="flex shrink-0 justify-end gap-3 px-8 py-4">
        <Button.Root size="compact" onClick={onCancel}>
          {fixable.length ? "Cancel" : "Close"}
        </Button.Root>
        {onEditTags && (
          <Button.Root
            size="compact"
            intent={fixable.length ? "neutral" : "primary"}
            onClick={onEditTags}
          >
            Edit tags…
          </Button.Root>
        )}
        {fixable.length > 0 && (
          <Button.Root size="compact" intent="primary" disabled={count === 0} onClick={onFix}>
            Fix selected{count ? ` (${count})` : ""}
          </Button.Root>
        )}
      </footer>
    </>
  );
}

function ProblemCard({
  problem,
  pick,
  onPick,
}: {
  problem: FixProblem;
  pick: string | undefined;
  onPick: (option: string | null) => void;
}) {
  const id = React.useId();
  const [first] = problem.options;
  const single = problem.options.length === 1 && first !== undefined;
  return (
    <li className="rounded-md border border-line px-3 py-2.5">
      <div className="flex items-start gap-2.5">
        {single && first ? (
          <input
            id={`${id}-box`}
            type="checkbox"
            className="app-checkbox mt-1"
            checked={pick === first.id}
            aria-label={`${problem.title}: ${first.label}`}
            onChange={(e) => onPick(e.target.checked ? first.id : null)}
          />
        ) : null}
        <div className="min-w-0 flex-1">
          <h3 className="text-[13.5px] font-semibold text-ink">{problem.title}</h3>
          {problem.consequence && <p className="text-[12.5px] text-body">{problem.consequence}</p>}
          <Songs songs={problem.songs} />
          {single && first ? (
            <Preview option={first} on={pick === first.id} />
          ) : problem.options.length > 1 ? (
            <fieldset className="mt-2 space-y-1.5 border-0 p-0">
              <legend className="sr-only">Choose a fix for: {problem.title}</legend>
              {problem.options.map((o) => (
                <div key={o.id} className="text-[13px]">
                  <label className="flex cursor-pointer items-center gap-2">
                    <input
                      type="radio"
                      name={id}
                      className="app-checkbox"
                      checked={pick === o.id}
                      onChange={() => onPick(o.id)}
                    />
                    {o.label}
                  </label>
                  <Preview option={o} on={pick === o.id} label={false} />
                </div>
              ))}
              <label className="flex cursor-pointer items-center gap-2 text-[13px] text-body">
                <input
                  type="radio"
                  name={id}
                  className="app-checkbox"
                  checked={pick === undefined}
                  onChange={() => onPick(null)}
                />
                Leave it as it is
              </label>
            </fieldset>
          ) : null}
          {problem.note && (
            <p className="mt-1.5 flex items-start gap-1.5 text-[12.5px] text-body">
              <svg
                className="mt-0.5 shrink-0"
                width="14"
                height="14"
                viewBox="0 0 16 16"
                fill="none"
                aria-hidden="true"
              >
                <circle cx="8" cy="8" r="6.5" stroke="currentColor" strokeWidth="1.3" />
                <path d="M8 7.2v4" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" />
                <circle cx="8" cy="4.8" r=".9" fill="currentColor" />
              </svg>
              <span>{problem.note}</span>
            </p>
          )}
        </div>
      </div>
    </li>
  );
}

function Preview({
  option,
  on,
  label = true,
}: {
  option: FixOption;
  on: boolean;
  label?: boolean;
}) {
  return (
    <div className={on ? "mt-1.5" : "mt-1.5 opacity-60"}>
      {label && single(option)}
      <ul className="max-h-28 space-y-0.5 overflow-auto rounded border border-line px-2 py-1 font-mono text-[11.5px] leading-5">
        {option.preview.map((line) => (
          <li key={line}>{line}</li>
        ))}
      </ul>
    </div>
  );
}

function single(option: FixOption) {
  return <p className="text-[12.5px] text-ink">{option.label}</p>;
}

function Songs({ songs }: { songs: string[] }) {
  if (songs.length === 0) return null;
  const list = (
    <ul className="mt-1 space-y-0.5 font-mono text-[11.5px] text-body">
      {songs.map((s) => (
        <li key={s}>{s}</li>
      ))}
    </ul>
  );
  if (songs.length <= FOLD_AFTER) return list;
  return (
    <details className="mt-1">
      <summary className="cursor-pointer text-[12.5px] text-body select-none">
        {plural(songs.length, "song")}
      </summary>
      <div className="max-h-28 overflow-auto">{list}</div>
    </details>
  );
}

function Done({
  report,
  undone,
  source,
  onUndo,
  onClose,
}: {
  report: FixReport;
  undone: boolean;
  source: boolean;
  onUndo: () => void;
  onClose: () => void;
}) {
  return (
    <Screen.Root aria-labelledby="fix-done">
      <h2
        id="fix-done"
        className="text-[22px] leading-tight font-light tracking-[-0.03em] text-ink"
      >
        {undone ? "Undone" : summaryLine(report)}
      </h2>
      <ul className="mx-auto mt-3 max-w-md space-y-1 text-left text-[13px] text-body">
        {report.done.map((l) => (
          <li key={l}>✓ {l}</li>
        ))}
        {report.notDone.map((l) => (
          <li key={l} className="text-warning">
            – {l}
          </li>
        ))}
        {report.errors.map((l) => (
          <li key={l} role="alert" className="text-error">
            ✗ {l}
          </li>
        ))}
      </ul>
      <Screen.Actions>
        {report.backup && !undone && !source && (
          <Button.Root size="compact" onClick={onUndo}>
            Undo
          </Button.Root>
        )}
        <Button.Root size="compact" intent="primary" onClick={onClose}>
          Done
        </Button.Root>
      </Screen.Actions>
    </Screen.Root>
  );
}
