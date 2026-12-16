import { screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { album, ipodLibrary, track } from "../src/dev/fixtures";
import type { AffectedSong, SyncPlan } from "../src/lib/types";
import { renderApp } from "./render";

/** The arguments of the last call of a command. */
function lastArgs(calls: { command: string; args: Record<string, unknown> }[], command: string) {
  const call = calls.filter((c) => c.command === command).at(-1);
  if (!call) throw new Error(`${command} was not called`);
  return call.args;
}

const affected: AffectedSong[] = [
  {
    albumId: "src-norah",
    album: "Come Away with Me",
    artist: "Norah Jones",
    source: "/home/demo/Music/Tidal/Norah Jones - Come Away/01.flac",
    fileName: "01.flac",
    quality: "FLAC · 24-bit · 192 kHz",
    reasons: ["Above 96 kHz: the iPod skips this file."],
    convertible: true,
    conversion: "converted: 24-bit/192 kHz → 24-bit/96 kHz",
  },
];

function plan(over: Partial<SyncPlan>): SyncPlan {
  return {
    ipodRoot: "/run/media/demo/IPOD",
    albums: [],
    copyCount: 1,
    bytes: 1000,
    free: 1_000_000,
    enoughSpace: true,
    coverCount: 0,
    tagChangeCount: 0,
    skipCount: 0,
    warnings: [],
    affected: [],
    needsDecision: false,
    convertCount: 0,
    missingExtensions: [],
    ...over,
  };
}

/** The plan asks what to do until a choice is in the options. */
const planSync = (a: Record<string, unknown>) => {
  const choice = (a.options as { unplayable: string | null }).unplayable;
  return choice
    ? plan({ affected, convertCount: choice === "convert" ? 1 : 0 })
    : plan({ affected, needsDecision: true });
};

async function openDialog(handlers: Record<string, (a: Record<string, unknown>) => unknown> = {}) {
  const app = await renderApp("sync", { handlers: { plan_sync: planSync, ...handlers } });
  await app.user.click(await screen.findByRole("button", { name: "Dismiss" }));
  const li = (await screen.findByRole("button", { name: "Come Away with Me" })).closest("li");
  await app.user.click(within(li as HTMLElement).getByRole("button", { name: "Add" }));
  await app.user.click(screen.getByRole("button", { name: "Sync" }));
  const dialog = await screen.findByRole("dialog");
  await within(dialog).findByText(/will not play on your iPod/);
  return { ...app, dialog };
}

describe("warning about songs the iPod cannot play", () => {
  it("lists the songs and offers Convert, Skip and Cancel", async () => {
    const { dialog } = await openDialog();
    expect(within(dialog).getByText("1 song will not play on your iPod")).toBeInTheDocument();
    expect(within(dialog).getByText(/24-bit\/192 kHz → 24-bit\/96 kHz/)).toBeInTheDocument();
    for (const name of ["Convert (downsample)", "Skip these songs", "Cancel"]) {
      expect(within(dialog).getByRole("button", { name })).toBeInTheDocument();
    }
    expect(within(dialog).getByRole("checkbox", { name: "Remember my choice" })).not.toBeChecked();
  });

  it("converts for this sync only when the choice is not remembered", async () => {
    const { user, mock, dialog } = await openDialog();
    await user.click(within(dialog).getByRole("button", { name: "Convert (downsample)" }));
    expect(await screen.findByText("Ready to sync")).toBeInTheDocument();
    const options = lastArgs(mock.calls, "plan_sync").options as { unplayable: string };
    expect(options.unplayable).toBe("convert");
    expect(
      mock.calls.some(
        (c) =>
          c.command === "save_settings" &&
          JSON.stringify(c.args).includes('"convertChoice":"convert"'),
      ),
    ).toBe(false);
  });

  it("skips the songs", async () => {
    const { user, mock, dialog } = await openDialog();
    await user.click(within(dialog).getByRole("button", { name: "Skip these songs" }));
    await screen.findByText("Ready to sync");
    const options = lastArgs(mock.calls, "plan_sync").options as { unplayable: string };
    expect(options.unplayable).toBe("skip");
  });

  it("cancels without syncing", async () => {
    const { user, mock, dialog } = await openDialog();
    await user.click(within(dialog).getByRole("button", { name: "Cancel" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(mock.calls.some((c) => c.command === "run_sync")).toBe(false);
  });

  it("saves the choice in the settings when asked to remember it", async () => {
    const { user, mock, dialog } = await openDialog();
    await user.click(within(dialog).getByRole("checkbox", { name: "Remember my choice" }));
    await user.click(within(dialog).getByRole("button", { name: "Skip these songs" }));
    await screen.findByText("Ready to sync");
    const saved = lastArgs(mock.calls, "save_settings").settings as { convertChoice: string };
    expect(saved.convertChoice).toBe("skip");
  });
});

describe("adding single songs", () => {
  it("turns Add into 'Add N selected songs' and picks only those songs", async () => {
    const { user, mock } = await renderApp("sync");
    await user.click(await screen.findByRole("button", { name: "Dismiss" }));
    await user.click(await screen.findByRole("button", { name: "High Times" }));
    const boxes = await screen.findAllByRole("checkbox");
    // The first box selects all songs; the next ones are the songs.
    await user.click(boxes[1] as HTMLElement);
    await user.click(boxes[2] as HTMLElement);
    await user.click(screen.getByRole("button", { name: "Add 2 selected songs" }));
    expect(screen.getByRole("status")).toHaveTextContent(/2 songs/);
    await user.click(screen.getByRole("button", { name: "Close" }));
    await user.click(screen.getByRole("button", { name: "Sync" }));
    await screen.findByRole("dialog");
    const songs = (lastArgs(mock.calls, "plan_sync").options as { songs: Record<string, string[]> })
      .songs;
    expect(songs["src-hightimes"]).toHaveLength(2);
  });

  it("offers the rest of a partly added album", async () => {
    const tracks = [1, 2, 3].map((n) =>
      track({ path: `/home/demo/Music/Tidal/Part/0${n}.flac`, track: n, onIpod: n === 1 }),
    );
    const part = album({
      id: "src-part",
      title: "Part Album",
      tracks,
      status: "partial",
      onIpod: 1,
    });
    const { user } = await renderApp("sync", {
      handlers: {
        scan_source: (a) => {
          (a.onProgress as { onmessage: (p: unknown) => void }).onmessage({
            done: 1,
            total: 1,
            file: "",
          });
          return { ...ipodLibrary(), root: "/home/demo/Music/Tidal", albums: [part] };
        },
      },
    });
    const li = (await screen.findByRole("button", { name: "Part Album" })).closest("li");
    expect(
      within(li as HTMLElement).getByText("Partly on iPod (1 of 3 songs)"),
    ).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Part Album" }));
    expect(
      await screen.findByRole("button", { name: "Add the remaining 2 songs" }),
    ).toBeInTheDocument();
  });
});

describe("Fix track order", () => {
  const tracks = [1, 2].map((n) =>
    track({ path: `/run/media/demo/IPOD/Music/Loose/00${n}_Song.flac`, track: null }),
  );
  const loose = album({
    id: "ipod-loose",
    title: "Loose Album",
    tracks,
    status: "onIpod",
    folder: "Loose",
    order: {
      state: "fromNames",
      numbers: tracks.map((t, i) => ({
        path: t.path,
        fileName: t.fileName,
        from: `00${i + 1}`,
        track: i + 1,
        disc: null,
      })),
    },
  });

  it("previews the track numbers and writes them only after confirming", async () => {
    const { user, mock } = await renderApp("library", {
      handlers: {
        scan_ipod: () => ({ ...ipodLibrary(), albums: [loose], trackCount: 2 }),
        fix_track_order: () => ({
          backup: {
            id: "b1",
            created: "2026-12-16T12:00:00Z",
            description: "Track order",
            entries: tracks.map((t) => ({ path: t.path, changes: [] })),
            undone: false,
          },
          done: 2,
          total: 2,
          cancelled: false,
          inPlace: 2,
          rewritten: 0,
        }),
      },
    });
    await user.click(await screen.findByRole("button", { name: "Loose Album" }));
    await user.click(await screen.findByRole("button", { name: "Fix track order…" }));
    const sheet = await screen.findByRole("dialog", { name: /Fix track order/ });
    expect(within(sheet).getByText(/Track number from file name: 001 → 1/)).toBeInTheDocument();
    expect(mock.calls.some((c) => c.command === "fix_track_order")).toBe(false);
    await user.click(within(sheet).getByRole("button", { name: "Fix track order" }));
    await waitFor(() =>
      expect(mock.calls.find((c) => c.command === "fix_track_order")?.args.albumId).toBe(
        "ipod-loose",
      ),
    );
  });
});
