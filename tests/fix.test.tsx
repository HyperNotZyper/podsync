import { act, screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { album, ipodLibrary, track } from "../src/dev/fixtures";
import type { EventChannel } from "../src/lib/backend";
import { scanIpod } from "../src/lib/store";
import { applyTagChange } from "../src/lib/tagActions";
import type { FixPlan, FixReport, IssueKind, SyncProgress } from "../src/lib/types";
import { renderApp } from "./render";

const issue = (kind: IssueKind) => ({
  kind,
  severity: "warning" as const,
  message: kind,
  tracks: [],
});

const songs = [1, 2, 3].map((n) =>
  track({ path: `/run/media/demo/IPOD/Music/Soundtrack/00${n}_Song.flac`, track: null }),
);
const soundtrack = album({
  id: "ipod-soundtrack",
  title: "Soundtrack",
  tracks: songs,
  status: "onIpod",
  folder: "Soundtrack",
  issues: [issue("trackNumbers"), issue("unplayable")],
});

const plan: FixPlan = {
  albumId: "ipod-soundtrack",
  title: "Soundtrack",
  side: "ipod",
  problems: [
    {
      id: "track-numbers",
      title: "Track numbers are missing",
      consequence: "The iPod may play the songs in the wrong order.",
      songs: ["001_Song.flac"],
      options: [
        {
          id: "from-names",
          label: "Write the track numbers from the file names",
          preview: ["001_Song.flac: Track number from file name: 001 → 1"],
          safe: true,
          edits: [],
        },
      ],
      defaultOption: "from-names",
      note: null,
    },
    {
      id: "unplayable",
      title: "2 songs cannot be played",
      consequence: "The iPod skips these songs.",
      songs: ["01 Big.flac (FLAC · 24-bit · 192 kHz)"],
      options: [
        {
          id: "convert",
          label: "Convert (downsample)",
          preview: ["01 Big.flac: Convert to 24-bit/96 kHz (from 192 kHz)"],
          safe: false,
          edits: [],
        },
        {
          id: "remove",
          label: "Remove from iPod",
          preview: ["01 Big.flac: remove from the iPod"],
          safe: false,
          edits: [],
        },
      ],
      defaultOption: null,
      note: null,
    },
    {
      id: "extension-flac",
      title: "The FLAC extension is not installed on the iPod",
      consequence: "3 songs stay at 0:00 until it is installed.",
      songs: [],
      options: [],
      defaultOption: null,
      note: "PodSync installs nothing. Install it with the RepriseOS Installer.",
    },
  ],
};

const report: FixReport = {
  problemsFixed: 2,
  filesChanged: 22,
  converted: 2,
  removed: 0,
  covers: 0,
  backup: { id: "b9", created: "", description: "Fix", entries: [], undone: false },
  cancelled: false,
  done: ["Changed tags of 20 songs", "Converted 2 songs"],
  notDone: [],
  errors: [],
};

async function openFix(handlers: Record<string, (a: Record<string, unknown>) => unknown> = {}) {
  const app = await renderApp("library", {
    handlers: {
      scan_ipod: () => ({ ...ipodLibrary(), albums: [soundtrack], trackCount: 3 }),
      plan_album_fixes: () => plan,
      apply_album_fixes: () => report,
      ...handlers,
    },
  });
  const li = (await screen.findByRole("button", { name: "Soundtrack" })).closest("li");
  await app.user.click(within(li as HTMLElement).getByRole("button", { name: "Fix" }));
  const dialog = await screen.findByRole("dialog", { name: /Fix “Soundtrack”/ });
  await within(dialog).findByText(/3 problems with “Soundtrack”/);
  return { ...app, dialog };
}

describe("Fix dialog", () => {
  it("opens from Fix, says what is wrong and what each fix changes, and writes nothing yet", async () => {
    const { mock, dialog } = await openFix();
    expect(within(dialog).getByText("Track numbers are missing")).toBeInTheDocument();
    expect(within(dialog).getByText(/wrong order/)).toBeInTheDocument();
    expect(
      within(dialog).getByText("001_Song.flac: Track number from file name: 001 → 1"),
    ).toBeInTheDocument();
    expect(within(dialog).getByText("2 songs cannot be played")).toBeInTheDocument();
    // The safe fix is ticked; the choice between Convert and Remove is left to you.
    expect(
      within(dialog).getByRole("checkbox", { name: /Track numbers are missing/ }),
    ).toBeChecked();
    expect(within(dialog).getByRole("radio", { name: "Leave it as it is" })).toBeChecked();
    expect(within(dialog).getByRole("button", { name: "Fix selected (1)" })).toBeEnabled();
    expect(mock.calls.some((c) => c.command === "apply_album_fixes")).toBe(false);
  });

  it("explains what PodSync cannot fix, without a fix control", async () => {
    const { dialog } = await openFix();
    expect(within(dialog).getByText(/FLAC extension is not installed/)).toBeInTheDocument();
    expect(within(dialog).getByText(/RepriseOS Installer/)).toBeInTheDocument();
    expect(within(dialog).queryByRole("checkbox", { name: /extension/ })).not.toBeInTheDocument();
  });

  it("fixes the ticked problems, shows the summary with Undo and reads the iPod again", async () => {
    const { user, mock, dialog } = await openFix({
      apply_album_fixes: (a) => {
        const channel = a.onProgress as EventChannel<SyncProgress>;
        channel.onmessage({
          phase: "tags",
          file: "",
          index: 4,
          count: 22,
          bytesDone: 1,
          bytesTotal: 9,
          etaSecs: 20,
        });
        return report;
      },
    });
    const scansBefore = mock.calls.filter((c) => c.command === "scan_ipod").length;
    await user.click(within(dialog).getByRole("radio", { name: "Convert (downsample)" }));
    await user.click(within(dialog).getByRole("button", { name: "Fix selected (2)" }));
    expect(
      (await screen.findAllByText("Fixed 2 problems, changed 22 files.")).length,
    ).toBeGreaterThan(0);
    expect(screen.getByText("✓ Converted 2 songs")).toBeInTheDocument();
    expect(screen.getAllByRole("button", { name: "Undo" }).length).toBeGreaterThan(0);
    const call = mock.calls.find((c) => c.command === "apply_album_fixes");
    expect(call?.args.choices).toEqual([
      { problem: "track-numbers", option: "from-names" },
      { problem: "unplayable", option: "convert" },
    ]);
    await waitFor(() =>
      expect(mock.calls.filter((c) => c.command === "scan_ipod").length).toBe(scansBefore + 1),
    );
  });

  it("asks once more before removing songs", async () => {
    const { user, mock, dialog } = await openFix();
    await user.click(within(dialog).getByRole("radio", { name: "Remove from iPod" }));
    await user.click(within(dialog).getByRole("button", { name: "Fix selected (2)" }));
    expect(await screen.findByText("Remove songs from the iPod?")).toBeInTheDocument();
    expect(mock.calls.some((c) => c.command === "apply_album_fixes")).toBe(false);
    await user.click(screen.getByRole("button", { name: "Remove and fix" }));
    await waitFor(() =>
      expect(mock.calls.some((c) => c.command === "apply_album_fixes")).toBe(true),
    );
  });

  it("Fix in the album details opens the same dialog", async () => {
    const { user } = await renderApp("library", {
      handlers: {
        scan_ipod: () => ({ ...ipodLibrary(), albums: [soundtrack], trackCount: 3 }),
        plan_album_fixes: () => plan,
      },
    });
    await user.click(await screen.findByRole("button", { name: "Soundtrack" }));
    await user.click(await screen.findByRole("button", { name: "Fix…" }));
    expect(await screen.findByRole("dialog", { name: /Fix “Soundtrack”/ })).toBeInTheDocument();
  });
});

describe("progress, Cancel and refreshing after a write", () => {
  it("shows 'Saving 5 of 22 songs…' with Estimating…, and Cancel stops it and says what was done", async () => {
    let finish: (v: unknown) => void = () => undefined;
    const { mock } = await renderApp("library", {
      handlers: {
        edit_tags: (a) => {
          (a.onProgress as EventChannel<SyncProgress>).onmessage({
            phase: "tags",
            file: "Album/05.flac",
            index: 4,
            count: 22,
            bytesDone: 4,
            bytesTotal: 22,
            etaSecs: null,
          });
          return new Promise((resolve) => {
            finish = resolve;
          });
        },
        cancel_sync: () => {
          finish({
            backup: { id: "b", created: "", description: "Edit tags", entries: [], undone: false },
            done: 5,
            total: 22,
            cancelled: true,
            inPlace: 5,
            rewritten: 0,
          });
        },
      },
    });
    await screen.findByRole("button", { name: "Discovery" });
    let result: Promise<string> = Promise.resolve("");
    act(() => {
      result = applyTagChange({
        side: "ipod",
        paths: ["/a.flac"],
        edit: { genre: "x" },
        target: "ipod",
        description: "Edit tags",
      });
    });
    const dialog = await screen.findByRole("dialog", { name: /Saving 1 song/ });
    expect(within(dialog).getByText(/Saving 5 of 22 songs…/)).toBeInTheDocument();
    expect(within(dialog).getByText(/Estimating…/)).toBeInTheDocument();
    act(() => {
      within(dialog).getByRole("button", { name: "Cancel" }).click();
    });
    expect(mock.calls.some((c) => c.command === "cancel_sync")).toBe(true);
    const message = await result;
    expect(message).toContain(
      "Stopped: changed 5 of 22 songs; the other 17 were left as they were",
    );
    expect(message).toContain("Undo");
  });

  it("shows the time left once the backend has an estimate", async () => {
    let send: (p: SyncProgress) => void = () => undefined;
    let finish: (v: unknown) => void = () => undefined;
    await renderApp("library", {
      handlers: {
        edit_tags: (a) => {
          send = (a.onProgress as EventChannel<SyncProgress>).onmessage;
          return new Promise((resolve) => {
            finish = resolve;
          });
        },
      },
    });
    await screen.findByRole("button", { name: "Discovery" });
    act(() => {
      void applyTagChange({
        side: "ipod",
        paths: ["/a.flac"],
        edit: { genre: "x" },
        target: "ipod",
        description: "Edit tags",
      });
    });
    await screen.findByRole("dialog");
    act(() =>
      send({
        phase: "tags",
        file: "",
        index: 9,
        count: 22,
        bytesDone: 9,
        bytesTotal: 22,
        etaSecs: 95,
      }),
    );
    expect(await screen.findByText(/Saving 10 of 22 songs…/)).toBeInTheDocument();
    expect(screen.getByText(/about 2 min left/)).toBeInTheDocument();
    act(() =>
      finish({ backup: null, done: 22, total: 22, cancelled: false, inPlace: 22, rewritten: 0 }),
    );
  });

  it("reads the iPod again after a write, once", async () => {
    const { mock } = await renderApp("library");
    await screen.findByRole("button", { name: "Discovery" });
    const before = mock.calls.filter((c) => c.command === "scan_ipod").length;
    await applyTagChange({
      side: "ipod",
      paths: ["/a.flac"],
      edit: { genre: "x" },
      target: "ipod",
      description: "Edit tags",
    });
    await waitFor(() =>
      expect(mock.calls.filter((c) => c.command === "scan_ipod").length).toBe(before + 1),
    );
  });

  it("starts one scan when several are asked for at once", async () => {
    const { mock } = await renderApp("library");
    await screen.findByRole("button", { name: "Discovery" });
    const before = mock.calls.filter((c) => c.command === "scan_ipod").length;
    await Promise.all([scanIpod(), scanIpod(), scanIpod()]);
    expect(mock.calls.filter((c) => c.command === "scan_ipod").length).toBe(before + 1);
  });
});

describe("the details show the copy on the iPod", () => {
  it("Sync Music shows the tags of the iPod copy of an album that is there", async () => {
    const copy = ipodLibrary();
    const first = copy.albums[0];
    if (!first) throw new Error("no fixture");
    first.tracks = first.tracks.map((t) => ({ ...t, albumArtist: "Merged Artist" }));
    const { user } = await renderApp("sync", { handlers: { scan_ipod: () => copy } });
    await user.click(await screen.findByRole("button", { name: "Dismiss" }));
    await user.click(await screen.findByRole("button", { name: "Discovery" }));
    expect(
      await screen.findByText(/songs on your iPod, as the iPod sees them/),
    ).toBeInTheDocument();
    expect((await screen.findAllByText("Merged Artist")).length).toBeGreaterThan(0);
  });
});

describe("A problem PodSync cannot fix itself", () => {
  const noAlbum = album({
    id: "ipod-unknown",
    title: "Unknown Album",
    tracks: songs.map((t) => ({ ...t, album: null })),
    status: "onIpod",
    folder: "Cover 440",
    issues: [issue("noAlbum")],
  });
  const stuck: FixPlan = {
    albumId: "ipod-unknown",
    title: "Unknown Album",
    side: "ipod",
    problems: [
      {
        id: "other-NoAlbum",
        title: 'No ALBUM tag: it goes into "Unknown Album".',
        consequence: "",
        songs: [],
        options: [],
        defaultOption: null,
        note: "PodSync cannot fix this by itself.",
      },
    ],
  };

  it("offers Edit tags… next to Close, shows the folder, and opens the tag editor for the album", async () => {
    const { user } = await renderApp("library", {
      handlers: {
        scan_ipod: () => ({ ...ipodLibrary(), albums: [noAlbum], trackCount: 3 }),
        plan_album_fixes: () => stuck,
      },
    });
    await user.click(await screen.findByRole("button", { name: "Fix" }));
    const dialog = await screen.findByRole("dialog", { name: /Fix “Unknown Album”/ });
    expect(await within(dialog).findByText(/\/Music\/Cover 440/)).toBeInTheDocument();
    expect(within(dialog).getAllByRole("button", { name: "Close" }).length).toBeGreaterThan(0);
    // The note has an icon, not a loose letter.
    expect(dialog).not.toHaveTextContent("ℹ");
    await user.click(within(dialog).getByRole("button", { name: "Edit tags…" }));
    expect(await screen.findByRole("dialog", { name: /tags/i })).toBeInTheDocument();
  });
});
