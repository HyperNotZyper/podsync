import { screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { album, ipodLibrary, track } from "../src/dev/fixtures";
import type { BatchPlan, BatchReport } from "../src/lib/types";
import { renderApp } from "./render";

const warn = [
  { kind: "trackNumbers" as const, severity: "warning" as const, message: "x", tracks: [] },
];
const mk = (title: string) =>
  album({
    id: `ipod-${title}`,
    title,
    status: "onIpod",
    folder: title,
    issues: warn,
    tracks: [track({ path: `/run/media/demo/IPOD/Music/${title}/01 One.flac`, title: "One" })],
  });
const albums = [mk("Alpha"), mk("Dookie"), mk("Unclear")];

const plan: BatchPlan = {
  albums: [
    {
      albumId: "ipod-Alpha",
      title: "Alpha",
      items: [
        {
          problem: "track-numbers",
          option: "from-names",
          label: "Write the track numbers from the file names",
          preview: ["01 One.flac: track 1"],
          undo: true,
        },
      ],
    },
    {
      albumId: "ipod-Dookie",
      title: "Dookie",
      items: [
        {
          problem: "unplayable",
          option: "convert",
          label: "Make it playable",
          preview: ["01 Song 1.wav: Convert to 16-bit/48 kHz stereo"],
          undo: false,
        },
      ],
    },
  ],
  needsInput: [
    {
      albumId: "ipod-Unclear",
      title: "Unclear",
      folder: "Unclear",
      problems: [
        {
          id: "track-numbers",
          title: "Track numbers are missing",
          note: "PodSync cannot take the order from the file names.",
        },
      ],
    },
    ...[1, 2, 3].map((n) => ({
      albumId: `ipod-Unknown${n}`,
      title: "Unknown Album",
      folder: `Cover ${n}`,
      problems: [
        {
          id: "other-NoAlbum",
          title: 'No ALBUM tag: it goes into "Unknown Album"',
          note: "PodSync cannot fix this by itself.",
        },
      ],
    })),
  ],
  asksPlayable: true,
  withUndo: 1,
  withoutUndo: 1,
  summary: "2 albums, 2 fixes: 1 can be undone, 1 cannot (a conversion has no Undo)",
};

const report: BatchReport = {
  subject: "2 albums",
  results: [
    {
      albumId: "ipod-Alpha",
      title: "Alpha",
      ok: true,
      summary: "Changed tags of 2 songs",
      errors: [],
      backup: "b1",
    },
    {
      albumId: "ipod-Dookie",
      title: "Dookie",
      ok: false,
      summary: "disk full",
      errors: ["disk full"],
      backup: null,
    },
  ],
  cancelled: false,
  notStarted: 0,
  backups: ["b1"],
};

const handlers = (extra = {}) => ({
  scan_ipod: () => ({ ...ipodLibrary(), albums, trackCount: 3 }),
  plan_fix_all: () => plan,
  ...extra,
});

describe("Fix all", () => {
  it("is disabled when nothing can be fixed", async () => {
    const { user } = await renderApp("library", {
      handlers: handlers({
        plan_fix_all: () => ({
          ...plan,
          albums: [],
          summary: "Nothing can be fixed without your input.",
        }),
      }),
    });
    await user.click(await screen.findByRole("button", { name: /^Issues/ }));
    expect(await screen.findByRole("button", { name: "Fix all (0)" })).toBeDisabled();
  });

  it("shows one preview, says what has an Undo, lists albums that need input, and confirms once", async () => {
    const { user, mock } = await renderApp("library", {
      handlers: handlers({ apply_fix_all: () => report }),
    });
    await user.click(await screen.findByRole("button", { name: /^Issues/ }));
    const button = await screen.findByRole("button", { name: "Fix all (2)" });
    await waitFor(() => expect(button).toBeEnabled());
    await user.click(button);
    const dialog = await screen.findByRole("dialog", { name: "Fix all" });
    expect(await within(dialog).findByText("Dookie")).toBeInTheDocument();
    expect(dialog).toHaveTextContent("can be undone");
    expect(dialog).toHaveTextContent("no Undo (the original stays in your music folder)");
    expect(dialog).toHaveTextContent("2 albums, 2 fixes: 1 can be undone, 1 cannot");
    // One batch choice, "Make it playable" by default; Remove from iPod is not offered.
    expect(within(dialog).getByRole("radio", { name: /Make it playable/ })).toBeChecked();
    expect(within(dialog).getByRole("radio", { name: /Save battery/ })).not.toBeChecked();
    expect(dialog).not.toHaveTextContent(/Remove from iPod\b(?!”)/);
    // Needs your input is apart, with a button to the ordinary Fix.
    const input = within(dialog).getByRole("list", { name: "Needs your input" });
    // Equal problems share one heading with a count; each album shows its folder.
    expect(input).toHaveTextContent("3 albums have no ALBUM tag");
    expect(input).toHaveTextContent("1 album needs track numbers PodSync cannot work out");
    expect(input).toHaveTextContent("Unknown Album · /Music/Cover 2");
    expect(input).not.toHaveTextContent(".:");
    expect(input.textContent?.match(/PodSync cannot fix this by itself/g)).toHaveLength(1);
    expect(
      within(input).getByRole("button", { name: "Fix Unclear · /Music/Unclear" }),
    ).toBeInTheDocument();
    // The title and the buttons are not inside the scrolling list.
    const footerButton = within(dialog).getByRole("button", { name: /^Fix all \(/ });
    expect(footerButton.closest(".overflow-y-auto")).toBeNull();
    expect(
      within(dialog).getByRole("heading", { name: "Fix all" }).closest(".overflow-y-auto"),
    ).toBeNull();
    expect(mock.calls.some((c) => c.command === "apply_fix_all")).toBe(false);

    await user.click(within(dialog).getByRole("button", { name: "Fix all (2 albums)" }));
    await waitFor(() => expect(mock.calls.some((c) => c.command === "apply_fix_all")).toBe(true));
    expect(mock.calls.find((c) => c.command === "apply_fix_all")?.args).toMatchObject({
      albumIds: ["ipod-Alpha", "ipod-Dookie"],
      playable: "makePlayable",
    });
    // Result: what worked and what failed, and Undo all for the albums with an Undo.
    const result = await screen.findByRole("dialog", { name: "Fix all result" });
    expect(result).toHaveTextContent("Fixed 1 album, 1 failed.");
    expect(within(result).getByRole("list", { name: "Results" })).toHaveTextContent(
      "✗ Dookie: disk full",
    );
    await user.click(within(result).getByRole("button", { name: "Undo all" }));
    await waitFor(() =>
      expect(mock.calls.find((c) => c.command === "undo_many")?.args).toEqual({ ids: ["b1"] }),
    );
  });

  it("sends Save battery as the one batch choice", async () => {
    const { user, mock } = await renderApp("library", {
      handlers: handlers({ apply_fix_all: () => report }),
    });
    await user.click(await screen.findByRole("button", { name: /^Issues/ }));
    await user.click(await screen.findByRole("button", { name: "Fix all (2)" }));
    const dialog = await screen.findByRole("dialog", { name: "Fix all" });
    await user.click(await within(dialog).findByRole("radio", { name: /Save battery/ }));
    await waitFor(() =>
      expect(mock.calls.filter((c) => c.command === "plan_fix_all").at(-1)?.args).toEqual({
        playable: "saveBattery",
      }),
    );
  });
});
