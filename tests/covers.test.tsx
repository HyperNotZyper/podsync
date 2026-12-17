import { screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { album, ipodLibrary, track } from "../src/dev/fixtures";
import type { CoverPlan, CoverReport, CoverRow, CoverScan, FolderSyncLog } from "../src/lib/types";
import { renderApp } from "./render";

const row = (partial: Partial<CoverRow> & { album: string }): CoverRow => ({
  albumId: `ipod-${partial.album}`,
  folder: partial.album,
  rel: `/Music/${partial.album}/cover.jpg`,
  file: `/run/media/demo/IPOD/Music/${partial.album}/cover.jpg`,
  status: "ok",
  reasons: [],
  facts: {
    format: "JPEG",
    width: 320,
    height: 320,
    coding: "baseline",
    sampling: "2x2,1x1,1x1",
    bytes: 20000,
  },
  rejected: null,
  embeddedArt: false,
  profileWritten: null,
  ...partial,
});

const scan: CoverScan = {
  rows: [
    row({ album: "Good" }),
    row({ album: "Wide", status: "needsFix", reasons: ["4:4:4 chroma"] }),
    row({
      album: "Bad",
      status: "rejected",
      rejected: "artwork unsupported or invalid image | /Music/Bad/cover.jpg",
    }),
    row({ album: "Bare", status: "noCover", rel: null, file: null, facts: null }),
  ],
  cancelled: false,
  summary: "4 covers: 1 OK, 1 needs fixing, 1 rejected by the iPod, 1 without a cover file",
};

const noLog: FolderSyncLog = {
  found: false,
  result: null,
  ok: null,
  toParse: null,
  summary: {},
  rejected: [],
  unknown: [],
  raw: [],
};

const plan: CoverPlan = {
  items: [
    {
      albumId: "ipod-Wide",
      album: "Wide",
      folder: "Wide",
      rel: "/Music/Wide/cover.jpg",
      replaces: "cover.jpg",
      reasons: ["4:4:4 chroma"],
      source: "cover.jpg in your music folder",
      change: "scaled to 320×320",
      profile: "A",
      rewrite: false,
    },
  ],
  skipped: [],
};

const report: CoverReport = {
  done: 1,
  total: 1,
  cancelled: false,
  errors: [],
  backup: null,
  written: [["Wide", "A"]],
};

describe("Cover Check", () => {
  it("shows the mandatory note, the summary, filters and the right buttons per status", async () => {
    const { user } = await renderApp("covers", {
      handlers: { scan_covers: () => scan, folder_sync_log: () => noLog },
    });
    expect(
      await screen.findByText(
        "OK means the file meets the known requirements and the iPod did not reject it in its last run. PodSync cannot see what the iPod screen shows, so check a few covers on the iPod itself.",
      ),
    ).toBeInTheDocument();
    expect(await screen.findByText(scan.summary)).toBeInTheDocument();
    expect(
      screen.getByText("No Folder Sync log found (Folder Sync not installed or not run yet)."),
    ).toBeInTheDocument();
    const list = screen.getByRole("list", { name: "Covers" });
    expect(within(list).getAllByRole("listitem")).toHaveLength(4);
    expect(screen.queryByText(/verified on/i)).toBeNull();

    await user.click(screen.getByRole("button", { name: "Rejected by iPod" }));
    const only = within(screen.getByRole("list", { name: "Covers" })).getAllByRole("listitem");
    expect(only).toHaveLength(1);
    expect(only[0]).toHaveTextContent("Bad");
    await user.click(screen.getByRole("button", { name: "All" }));
    const good = within(list).getByText("Good").closest("li") as HTMLElement;
    expect(
      within(good).getByRole("button", { name: "Looks wrong on the iPod" }),
    ).toBeInTheDocument();
    expect(within(good).getByRole("button", { name: "Rewrite" })).toBeInTheDocument();
  });

  it("previews before writing, writes only after confirming, and says what to do next", async () => {
    const { user, mock } = await renderApp("covers", {
      handlers: {
        scan_covers: () => scan,
        folder_sync_log: () => noLog,
        plan_cover_fixes: () => plan,
        apply_cover_fixes: () => report,
      },
    });
    await screen.findByText(scan.summary);
    await user.click(screen.getByRole("button", { name: "Fix all that need fixing" }));
    const dialog = await screen.findByRole("dialog");
    expect(await within(dialog).findByText(/replaces cover.jpg/)).toBeInTheDocument();
    expect(dialog).toHaveTextContent("cover.jpg in your music folder");
    expect(dialog).toHaveTextContent("profile A (standard Huffman tables)");
    expect(mock.calls.some((c) => c.command === "apply_cover_fixes")).toBe(false);
    await user.click(within(dialog).getByRole("button", { name: "Write cover" }));
    await waitFor(() =>
      expect(mock.calls.some((c) => c.command === "apply_cover_fixes")).toBe(true),
    );
    expect(
      await screen.findByText(
        /Eject the iPod and let Folder Sync run \(or start it from Settings > Folder Sync on the iPod\), then reconnect and choose Check Folder Sync log\./,
      ),
    ).toBeInTheDocument();
  });

  it("marks a cover as wrong locally and only then offers profile B", async () => {
    let marked = false;
    const { user, mock } = await renderApp("covers", {
      handlers: {
        scan_covers: () => ({
          ...scan,
          rows: [marked ? row({ album: "Good", status: "markedWrong" }) : row({ album: "Good" })],
        }),
        folder_sync_log: () => noLog,
        mark_cover: () => {
          marked = true;
        },
      },
    });
    await user.click(await screen.findByRole("button", { name: "Looks wrong on the iPod" }));
    const list = await screen.findByRole("list", { name: "Covers" });
    expect(await within(list).findByText("Marked as wrong")).toBeInTheDocument();
    expect(mock.calls.find((c) => c.command === "mark_cover")?.args).toEqual({
      folder: "Good",
      wrong: true,
    });
    expect(screen.getByRole("button", { name: "Try profile B" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Rewrite" })).toBeInTheDocument();
  });

  it("keeps a fixed cover as waiting until the user says the import ran", async () => {
    let checked = false;
    const { user, mock } = await renderApp("covers", {
      handlers: {
        scan_covers: () => ({
          ...scan,
          rows: [row({ album: "Wide", status: checked ? "notRejected" : "waiting" })],
        }),
        folder_sync_log: (a) => {
          if (a.ack) checked = true;
          return { ...noLog, found: true, ok: true, result: 0, toParse: 1 };
        },
      },
    });
    expect(await screen.findByText("Fixed, waiting for the iPod to import it")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "I ran the import, check the log" }));
    expect(await screen.findByText("Not rejected in the last Folder Sync run")).toBeInTheDocument();
    expect(mock.calls.some((c) => c.command === "folder_sync_log" && c.args.ack === true)).toBe(
      true,
    );
    expect(screen.queryByText(/verified/i)).toBeNull();
  });

  it("copies the report text", async () => {
    const { user } = await renderApp("covers", {
      handlers: {
        scan_covers: () => scan,
        folder_sync_log: () => noLog,
        cover_report: () => "PodSync Cover Check report\n[Bad] Rejected by iPod",
      },
    });
    await screen.findByText(scan.summary);
    await user.click(screen.getByRole("button", { name: "Copy report" }));
    await waitFor(async () =>
      expect(await navigator.clipboard.readText()).toContain("[Bad] Rejected by iPod"),
    );
  });
});

describe("Last Folder Sync run", () => {
  const songs = [
    track({
      path: "/run/media/demo/IPOD/Music/Manners/01 One.flac",
      fileName: "01 One.flac",
      title: "One",
    }),
  ];
  const manners = album({
    id: "ipod-manners",
    title: "Manners",
    tracks: songs,
    status: "onIpod",
    folder: "Manners",
  });
  const withLog: FolderSyncLog = {
    found: true,
    result: 0,
    ok: true,
    toParse: 62,
    summary: { result: "0" },
    rejected: [
      {
        path: "/Music/Manners/cover.jpg",
        message: "artwork unsupported or invalid image",
        folder: "Manners",
      },
    ],
    unknown: ["something new"],
    raw: ["artwork unsupported or invalid image | /Music/Manners/cover.jpg", "something new"],
  };

  it("lists rejected covers by album with a Fix cover button and a raw log", async () => {
    await renderApp("device", {
      handlers: {
        scan_ipod: () => ({ ...ipodLibrary(), albums: [manners], trackCount: 1 }),
        folder_sync_log: () => withLog,
        plan_cover_fixes: () => ({
          ...plan,
          items: [
            { ...plan.items[0], albumId: "ipod-manners", album: "Manners" },
          ] as CoverPlan["items"],
        }),
      },
    });
    expect(
      await screen.findByText("The last run finished OK. Items read: 62."),
    ).toBeInTheDocument();
    const rejected = await screen.findByRole("list", { name: "Rejected covers" });
    expect(rejected).toHaveTextContent("Manners");
    expect(screen.getByText("From the last Folder Sync run.")).toBeInTheDocument();
    expect(screen.getByText("Raw log")).toBeInTheDocument();
    expect(within(rejected).getByRole("button", { name: "Fix cover" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Check Folder Sync log" })).toBeInTheDocument();
  });

  it("says so when there is no log", async () => {
    await renderApp("device", { handlers: { folder_sync_log: () => noLog } });
    expect(
      await screen.findByText(
        "No Folder Sync log found (Folder Sync not installed or not run yet).",
      ),
    ).toBeInTheDocument();
  });
});
